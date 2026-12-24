//! Short deictic corrections need exactly two grounded referents in the
//! speaker's current session. Additional possibilities require an owner edit.
use super::{apply, owners};
use crate::personal::{
    Result,
    store::{self, Connection, Fields, Statements, key, string},
};
use clumsies_bridge::api::{IdentityAction, IdentityEdit, StatementVersion};
use clumsies_memory::{
    Id, Timestamp,
    experience::Observation,
    knowledge::{Evidence, Origin, Relation},
    record::Fact,
    world::name_key,
};
use regex::Regex;
use std::sync::LazyLock;

static PAIR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:(?:等等|等一下|更正一下|不对)[，, ]*)?这两(?:个|位)\s*([\p{Han}[:alnum:]_.+-]{1,48}?)\s*(不是|是)同一(?:个|位)人[。！!]?$")
        .expect("two explicitly compared people")
});

struct Mention {
    node: Id,
    peer: Id,
    statement: StatementVersion,
    event: Id,
    start: Option<u32>,
}

pub(in crate::personal) fn compares_identities(text: &str) -> bool {
    PAIR.is_match(text.trim())
}

pub(in crate::personal) fn clarify(
    tx: &mut Connection,
    event: &Observation,
    input: &str,
    at: Timestamp,
) -> Result<Option<Vec<Id>>> {
    let Some(captures) = PAIR.captures(input.trim()) else {
        return Ok(None);
    };
    let name = &captures[1];
    let split = &captures[2] == "不是";
    let rows = tx.rows(
        "SELECT n.source_id,n.entity_id,m.event_id,o.occurred,o.seq FROM entity_names n
         JOIN memory_events m ON m.source_id=n.source_id
         JOIN records o ON o.id=m.event_id
         WHERE n.alias_name=$1 AND n.searchable=true AND n.role IN ('subject','object')
         AND o.session_key=$2 AND o.kind='observation' AND o.actor='user' AND o.deleted=false
         ORDER BY o.occurred ASC, o.seq ASC LIMIT 33",
        &[string(&name_key(name)), key(event.source.session_id())],
    )?;
    if rows.len() > 32 {
        return Ok(Some(vec![]));
    }
    let mut mentions = Vec::<Mention>::new();
    for row in rows {
        if row.int("occurred")? > event.occurred_at.unwrap_or(event.seen_at) {
            return Ok(Some(vec![]));
        }
        let doc = store::get(tx, row.id("source_id")?)?;
        if mentions.iter().any(|m| m.statement.id == doc.id) {
            continue;
        }
        let Fact::Knowledge(k) = doc.fact else {
            return Ok(Some(vec![]));
        };
        let r = k.current();
        let node = row.id("entity_id")?;
        let Some(person) = r.participant(node) else {
            return Ok(Some(vec![]));
        };
        if person.kind != "person"
            || person.name == "本人"
            || person.identity.is_some()
            || r.origin != Origin::Explicit
            || r.bindings
                .iter()
                .any(|b| b.to == node && (b.from == b.to || b.observation.is_none()))
        {
            return Ok(Some(vec![]));
        }
        let Some(claim) = r.meaning.claim.as_ref() else {
            return Ok(Some(vec![]));
        };
        if claim.is_instruction() || claim.attribute.is_some() || claim.predicate == "also_known_as"
        {
            continue;
        }
        let mut others = claim
            .participants
            .iter()
            .filter(|p| matches!(p.role.as_str(), "subject" | "object") && p.entity.id() != node);
        let Some(other) = others.next() else {
            return Ok(Some(vec![]));
        };
        if others.next().is_some() {
            return Ok(Some(vec![]));
        }
        let event = row.id("event_id")?;
        let start = r
            .evidence
            .iter()
            .find(|e| e.observation == event && e.relation == Relation::Supports)
            .and_then(|e| {
                e.mentions.iter().find(|m| {
                    claim
                        .participants
                        .get(m.participant)
                        .is_some_and(|p| p.entity.id() == node)
                })
            })
            .map(|m| m.start);
        mentions.push(Mention {
            node,
            peer: other.entity.id(),
            event,
            start,
            statement: StatementVersion {
                id: doc.id,
                version: doc.version,
            },
        });
    }
    let [a, b] = mentions.as_slice() else {
        return Ok(Some(vec![]));
    };
    // A join has no ordering within one observation. Keep the first literal
    // mention's identity, and never split two roles of a single mention.
    let (a, b) = if a.event == b.event {
        match (a.start, b.start) {
            (Some(x), Some(y)) if x < y => (a, b),
            (Some(x), Some(y)) if x > y => (b, a),
            _ => return Ok(Some(vec![])),
        }
    } else {
        (a, b)
    };
    if a.peer == b.peer || split != (a.node == b.node) {
        return Ok(Some(vec![]));
    }
    let (action, note) = if split {
        (
            IdentityAction::Split,
            format!("这里的{name}是另一位同名者。"),
        )
    } else {
        if owners(tx, b.node)?.len() != 1 {
            return Ok(Some(vec![]));
        }
        (
            IdentityAction::Merge { into: a.node },
            format!("两处提到的{name}是同一个人。"),
        )
    };
    let edit = IdentityEdit {
        from: b.node,
        action,
        statements: vec![b.statement],
    };
    let reason = Evidence {
        mentions: vec![],
        observation: event.source.id(),
        experience: event.experience,
        recorded_at: Some(at),
        relation: Relation::Qualifies,
        qualification: Some(note),
    };
    let result = apply(tx, edit, Some(reason), at)?;
    Ok(Some(result.statements.iter().map(|s| s.id).collect()))
}
