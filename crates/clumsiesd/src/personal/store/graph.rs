//! Identity and typed evidence links live in the same HawDB transaction
//! as their relational payload. No parallel edge table or eventual copy.
use super::{Connection, Fields, Result, key, string};
use crate::personal::index::projection::Node;
use clumsies_memory::Id;
use hawdb::Value;
use std::collections::BTreeMap;

pub(super) fn replace(conn: &mut Connection<'_>, node: &Node) -> Result<()> {
    let id = BTreeMap::from([("id".to_owned(), key(node.id))]);
    // Child nodes belong to their owning observation or knowledge. Remove
    // superseded ones so a deletion does not leave a detached feedback trail.
    let old = conn.query_with_params(
        "MATCH (m:Memory {id: $id})-[r:LINK]->(n:Memory) RETURN n.id AS target, r.relation AS rel",
        &id,
    )?;
    for row in old.rows.into_rows() {
        if matches!(row.text("rel")?, "current" | "previous" | "has_feedback") {
            let child = row.id("target")?;
            if !node.children.iter().any(|n| n.id == child) {
                erase(conn, child)?;
            }
        }
    }
    if node.deleted {
        return erase(conn, node.id);
    }
    for item in std::iter::once(node).chain(node.children.iter()) {
        ensure(conn, item.id)?;
        conn.query_with_params(
            "MATCH (m:Memory {id: $id})
             SET m.title = $title, m.content = $content, m.category = $kind,
                 m.revision = $version, m.importance = $importance
             RETURN id(m) AS node_id",
            &BTreeMap::from([
                ("id".to_owned(), key(item.id)),
                ("title".to_owned(), string(&item.title)),
                ("content".to_owned(), string(&item.content)),
                ("kind".to_owned(), string(item.kind)),
                ("version".to_owned(), key(item.version)),
                ("importance".to_owned(), Value::Float(item.importance)),
            ]),
        )?;
        conn.query_with_params(
            "MATCH (m:Memory {id: $id})-[r:LINK]->(t:Memory) DELETE r",
            &BTreeMap::from([("id".to_owned(), key(item.id))]),
        )?;
        for (relation, target) in &item.edges {
            ensure(conn, *target)?;
            conn.query_with_params(
                "MATCH (a:Memory {id: $source}), (b:Memory {id: $target})
                CREATE (a)-[:LINK {relation: $relation}]->(b)",
                &BTreeMap::from([
                    ("source".to_owned(), key(item.id)),
                    ("target".to_owned(), key(*target)),
                    ("relation".to_owned(), string(relation)),
                ]),
            )?;
        }
    }
    Ok(())
}

pub(super) fn ensure(conn: &mut Connection<'_>, id: Id) -> Result<()> {
    let params = BTreeMap::from([("id".to_owned(), key(id))]);
    let result = conn.query_with_params(
        "MATCH (m:Memory {id: $id}) RETURN m.id AS identifier",
        &params,
    )?;
    if result.rows.is_empty() {
        conn.query_with_params("CREATE (:Memory {id: $id})", &params)?;
    }
    Ok(())
}

pub(super) fn erase(conn: &mut Connection<'_>, id: Id) -> Result<()> {
    conn.query_with_params(
        "MATCH (m:Memory {id: $id}) DETACH DELETE m",
        &BTreeMap::from([("id".to_owned(), key(id))]),
    )?;
    Ok(())
}

pub(in crate::personal) fn incoming(
    conn: &mut Connection<'_>,
    id: Id,
    relations: &[&str],
) -> Result<Vec<Id>> {
    links(
        conn,
        id,
        relations,
        "MATCH (s:Memory)-[r:LINK]->(m:Memory {id: $id}) RETURN s.id AS target, r.relation AS rel",
    )
}
pub(in crate::personal) fn outgoing(
    conn: &mut Connection<'_>,
    id: Id,
    relations: &[&str],
) -> Result<Vec<Id>> {
    links(
        conn,
        id,
        relations,
        "MATCH (m:Memory {id: $id})-[r:LINK]->(t:Memory) RETURN t.id AS target, r.relation AS rel",
    )
}
fn links(conn: &mut Connection<'_>, id: Id, relations: &[&str], query: &str) -> Result<Vec<Id>> {
    let rows = conn
        .query_with_params(query, &BTreeMap::from([("id".to_owned(), key(id))]))?
        .rows
        .into_rows();
    let mut result = Vec::new();
    for row in rows {
        if relations.is_empty() || relations.contains(&row.text("rel")?) {
            result.push(row.id("target")?);
        }
    }
    result.sort_unstable();
    result.dedup();
    Ok(result)
}
