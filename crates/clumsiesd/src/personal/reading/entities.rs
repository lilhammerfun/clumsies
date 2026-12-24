//! Owner searches do not create recall records or strengthen a memory.
use super::{PAGE, Result, RuleError, Store, item, page, store};
use clumsies_bridge::library::{Item, Page, Subject};
use clumsies_memory::{Id, record::Document, world::name_key};
use hawdb::Value;
use store::{Connection, Fields, Statements, key, string};

impl Store {
    pub async fn entities(&self, text: String, offset: u32) -> Result<Page<Subject>> {
        self.read(move |tx| names(tx, &text, offset, PAGE)).await
    }

    pub async fn entity_memories(&self, id: Id, offset: u32) -> Result<Page<Item>> {
        self.read(move |tx| {
            let items = documents(tx, id, offset, PAGE + 1, false)?
                .iter()
                .map(item)
                .collect::<Result<Vec<_>>>()?;
            Ok(page(items, offset, PAGE))
        })
        .await
    }
}

pub(super) fn names(
    tx: &mut Connection,
    text: &str,
    offset: u32,
    limit: usize,
) -> Result<Page<Subject>> {
    if text.len() > 1024 {
        return Err(RuleError::Invalid("search length").into());
    }
    let text = name_key(text);
    // Wildcards in technology names are literal. An alias resolves to its
    // owner, never to a second destination representing the spelling.
    let mut params = vec![
        string(&text),
        Value::Int((limit + 1) as i64),
        Value::Int(offset.into()),
    ];
    let tier = |priority: u8, condition: &str| {
        format!(
            "SELECT source_id,entity_id,{priority} AS priority FROM entity_names
             WHERE role<>'observed_in' AND entity_kind<>'alias' AND {condition}"
        )
    };
    let matches = if text.is_empty() {
        params[0] = string("%");
        tier(0, "alias_name LIKE $1")
    } else if text.contains(['%', '_', '\\']) {
        tier(0, "alias_name=$1")
    } else {
        params.push(string(&format!("{text}%")));
        params.push(string(&format!("%{text}%")));
        [
            tier(0, "alias_name=$1"),
            tier(1, "alias_name LIKE $4"),
            tier(2, "alias_name LIKE $5"),
        ]
        .join(" UNION ALL ")
    };
    // Rank each identity by its best matching spelling before pagination.
    // The most recent matching record supplies the display label.
    let sql = format!(
        "SELECT DISTINCT n.entity_id,n.display_name,n.entity_kind,x.priority
         FROM entity_names n JOIN records r ON n.source_id=r.id
         JOIN (SELECT e.entity_id AS eid, MAX(s.seq) AS recent, MIN(e.priority) AS priority
               FROM ({matches}) e JOIN records s ON e.source_id=s.id
               WHERE s.kind='knowledge' AND s.deleted=false AND s.status='active'
               GROUP BY e.entity_id) x ON x.eid=n.entity_id AND x.recent=r.seq
         WHERE n.role<>'observed_in' AND r.deleted=false AND r.status='active'
         ORDER BY x.priority,n.display_name,n.entity_id LIMIT $2 OFFSET $3"
    );
    let mut items = tx
        .rows(&sql, &params)?
        .iter()
        .map(|row| {
            Ok(Subject {
                id: row.id("entity_id")?,
                name: row.text("display_name")?.into(),
                kind: row.text("entity_kind")?.into(),
            })
        })
        .collect::<Result<Vec<_>>>()?;
    if items.is_empty()
        && offset == 0
        && text.chars().count() >= 5
        && text.chars().all(char::is_alphabetic)
    {
        // Suggestions are owner navigation only. No similarity score can
        // establish a new alias, select a checkout or disclose a memory.
        items = similar_names(tx, &text, limit.min(5))?;
    }
    Ok(page(items, offset, limit))
}

fn similar_names(tx: &mut Connection, name: &str, limit: usize) -> Result<Vec<Subject>> {
    use rapidfuzz::distance::damerau_levenshtein;
    use std::collections::BTreeMap;
    let prefix: String = name.chars().take(2).collect();
    let rows = tx.rows(
        "SELECT DISTINCT entity_id,alias_name,display_name,entity_kind FROM entity_names
         WHERE prefix=$1 AND searchable=true AND role<>'mentions' AND role<>'observed_in'
         AND entity_kind<>'alias' ORDER BY alias_name,entity_id LIMIT 513",
        &[string(&prefix)],
    )?;
    if rows.len() > 512 {
        return Ok(vec![]);
    }
    let mut suggestions = BTreeMap::new();
    for row in rows {
        let candidate = row.text("alias_name")?;
        if candidate.chars().count() < 5
            || !candidate.chars().all(char::is_alphabetic)
            || damerau_levenshtein::distance(name.chars(), candidate.chars()) != 1
        {
            continue;
        }
        let id = row.id("entity_id")?;
        suggestions.entry(id).or_insert(Subject {
            id,
            name: row.text("display_name")?.into(),
            kind: row.text("entity_kind")?.into(),
        });
    }
    let mut values = suggestions.into_values().collect::<Vec<_>>();
    values.sort_by(|a, b| a.name.cmp(&b.name));
    values.truncate(limit);
    Ok(values)
}

// A conversation's location is not its subject. Only explicit participants
// and actual applicability are navigation links.
const RELATED: &str = "kind='knowledge' AND deleted=false AND status<>'revoked'
    AND id IN (SELECT source_id FROM entity_names WHERE entity_id=$1 AND role<>'observed_in')
    ORDER BY changed DESC,seq DESC LIMIT $2 OFFSET $3";

fn params(id: Id, offset: u32, limit: usize) -> [Value; 3] {
    [key(id), Value::Int(limit as i64), Value::Int(offset.into())]
}

pub(super) fn statements(
    tx: &mut Connection,
    id: Id,
    offset: u32,
    limit: usize,
) -> Result<Vec<Id>> {
    tx.rows(
        &format!("SELECT id FROM records WHERE {RELATED}"),
        &params(id, offset, limit),
    )?
    .iter()
    .map(|r| r.id("id"))
    .collect()
}

pub(super) fn active_documents(
    tx: &mut Connection,
    id: Id,
    offset: u32,
    limit: usize,
) -> Result<Vec<Document>> {
    documents(tx, id, offset, limit, true)
}

fn documents(
    tx: &mut Connection,
    id: Id,
    offset: u32,
    limit: usize,
    active_only: bool,
) -> Result<Vec<Document>> {
    let active = if active_only {
        "status='active' AND "
    } else {
        ""
    };
    tx.rows(
        &format!(
            "SELECT id,version,content,digest,compressed FROM records WHERE {active}{RELATED}"
        ),
        &params(id, offset, limit),
    )?
    .iter()
    .map(store::decode)
    .collect()
}
