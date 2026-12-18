//! HawDB relational payload, native graph and indexing obligations. The
//! checksum covers canonical bytes before lossless compression.
use super::{Connection, Error, Fields, Result, Statements, graph, key, optional, string};
use crate::personal::index::projection::Node;
use clumsies_memory::{
    Id, RuleError,
    experience::Actor,
    knowledge::Validity,
    record::{Document, Fact},
    sync::MAX_DOCUMENT_BYTES,
    text,
};
use hawdb::{Row, Value};
use sha2::{Digest, Sha256};
use std::io::Read;

pub(in crate::personal) fn fetch(conn: &mut Connection, id: Id) -> Result<Option<Document>> {
    conn.one(
        "SELECT id,version,content,digest,compressed FROM records WHERE id=$1",
        &[key(id)],
    )?
    .as_ref()
    .map(decode)
    .transpose()
}
pub(in crate::personal) fn get(conn: &mut Connection, id: Id) -> Result<Document> {
    fetch(conn, id)?
        .filter(|d| !d.fact.deleted())
        .ok_or(Error::Missing)
}
pub(in crate::personal) fn decode(row: &Row) -> Result<Document> {
    let buffer = row.bytes("content")?;
    let mut uncompressed = Vec::new();
    let bytes = if row.flag("compressed")? {
        let reader = zstd::stream::read::Decoder::new(buffer).map_err(|_| Error::Integrity)?;
        reader
            .take(MAX_DOCUMENT_BYTES as u64 + 1)
            .read_to_end(&mut uncompressed)
            .map_err(|_| Error::Integrity)?;
        uncompressed.as_slice()
    } else {
        buffer
    };
    if bytes.len() > MAX_DOCUMENT_BYTES
        || Sha256::digest(bytes).as_slice() != row.bytes("digest")?
    {
        return Err(Error::Integrity);
    }
    let doc: Document = serde_json::from_slice(bytes)?;
    if doc.id != row.id("id")? || doc.version != row.id("version")? {
        return Err(Error::Integrity);
    }
    Ok(doc)
}

pub(in crate::personal) fn put(conn: &mut Connection, doc: &Document) -> Result<()> {
    save(conn, doc, None)
}

pub(in crate::personal) fn write_remote(
    conn: &mut Connection,
    doc: &Document,
    base: Id,
) -> Result<()> {
    save(conn, doc, Some(base))
}

pub(in crate::personal) fn keywords(
    conn: &mut Connection,
    text: &str,
    limit: usize,
) -> Result<Vec<Id>> {
    if text.trim().is_empty() {
        return Ok(vec![]);
    }
    let query = text::short(text, 512);
    let rows = conn.rows(
        "SELECT id FROM text_search('memory_words', $1, top_k => $2) AS m WHERE m.deleted=false",
        &[string(&query), Value::Int(limit.clamp(1, 1000) as i64)],
    )?;
    rows.iter().map(|row| row.id("id")).collect()
}

struct Projection<'a> {
    session: Option<Id>,
    actor: Option<&'static str>,
    occurred: Option<i64>,
    status: Option<&'static str>,
    explicit: bool,
    descriptive: bool,
    application: &'static str,
    only_here: bool,
    title: &'a str,
    topic: &'a str,
}
impl<'a> From<&'a Fact> for Projection<'a> {
    fn from(fact: &'a Fact) -> Self {
        let mut f = Self {
            session: None,
            actor: None,
            occurred: None,
            status: None,
            explicit: false,
            descriptive: false,
            application: "unbound",
            only_here: false,
            title: "",
            topic: "",
        };
        match fact {
            Fact::Experience(v) => {
                f.session = Some(v.session);
                f.occurred = Some(v.started_at);
                f.title = &v.goal;
                f.topic = &v.host;
            }
            Fact::Observation(v) => {
                f.session = Some(v.source.session_id());
                f.actor = Some(match v.actor {
                    Actor::User => "user",
                    Actor::Assistant => "assistant",
                    Actor::Tool => "tool",
                    Actor::Expectation => "expectation",
                    Actor::Result => "result",
                });
                f.occurred = Some(v.occurred_at.unwrap_or(v.seen_at));
            }
            Fact::Knowledge(k) => {
                let r = k.current();
                f.title = &r.meaning.title;
                f.topic = &r.meaning.topic;
                f.explicit = r.origin.is_explicit();
                if let Some(claim) = &r.meaning.claim {
                    use clumsies_memory::world::ProjectScope;
                    f.descriptive = !claim.is_instruction();
                    f.application = match claim.application {
                        ProjectScope::AllProjects => "all_projects",
                        ProjectScope::Projects { .. } => "projects",
                        ProjectScope::Unresolved { .. } => "unresolved",
                        ProjectScope::Unspecified {
                            observed_in: Some(_),
                        } => "context",
                        ProjectScope::Unspecified { observed_in: None } => "unbound",
                    };
                }
                f.only_here = r.meaning.only_here;
                f.status = Some(match r.validity {
                    Validity::Active => "active",
                    Validity::Candidate => "candidate",
                    Validity::NeedsClarification => "needs_clarification",
                    Validity::Superseded => "superseded",
                    Validity::Revoked => "revoked",
                });
            }
            _ => {}
        }
        f
    }
}

pub(super) fn project_scope(tx: &mut Connection, doc: &Document) -> Result<()> {
    let fields = Projection::from(&doc.fact);
    tx.exec(
        "UPDATE records SET descriptive=$1,application=$2 WHERE id=$3",
        &[
            Value::Bool(fields.descriptive),
            string(fields.application),
            key(doc.id),
        ],
    )
}

fn save(conn: &mut Connection<'_>, doc: &Document, remote_base: Option<Id>) -> Result<()> {
    doc.validate()?;
    let mut base = remote_base;
    if let Some(current) = conn.one(
        "SELECT base,kind,parent,deleted FROM records WHERE id=$1",
        &[key(doc.id)],
    )? {
        if current.flag("deleted")? && !doc.fact.deleted() {
            return Err(RuleError::SourceUnavailable.into());
        }
        if current.text("kind")? != doc.fact.kind().as_str()
            || current.optional_id("parent")? != doc.fact.parent()
        {
            return Err(Error::Integrity);
        }
        base = base.or(current.optional_id("base")?);
    }
    let bytes = serde_json::to_vec(doc)?;
    if bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(RuleError::Invalid("record size").into());
    }
    let digest = Sha256::digest(&bytes);
    let compressed = bytes.len() >= 4096;
    let content = if compressed {
        zstd::stream::encode_all(bytes.as_slice(), 3)?
    } else {
        bytes
    };
    let fields = Projection::from(&doc.fact);
    let seq = conn
        .one(
            "UPDATE library SET generation=generation+1 WHERE singleton=1 RETURNING generation",
            &[],
        )?
        .ok_or(Error::Integrity)?
        .int("generation")?;
    let searchable = doc.fact.index_text();
    const UPSERT: &str = "INSERT INTO records(
        id, kind, parent, version, base, dirty, changed, seq, deleted, session_key,
        actor, occurred, status, explicit_rule, title, topic, searchable,
        content, compressed, digest, only_here,descriptive,application)
      VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23)
      ON CONFLICT(id) DO UPDATE SET
        version=excluded.version, base=excluded.base, dirty=excluded.dirty,
        changed=excluded.changed, seq=excluded.seq, deleted=excluded.deleted,
        session_key=excluded.session_key, actor=excluded.actor, occurred=excluded.occurred,
        status=excluded.status, explicit_rule=excluded.explicit_rule, title=excluded.title,
        topic=excluded.topic, searchable=excluded.searchable, content=excluded.content,
        compressed=excluded.compressed, digest=excluded.digest, only_here=excluded.only_here,
        descriptive=excluded.descriptive, application=excluded.application";
    conn.exec(
        UPSERT,
        &[
            key(doc.id),
            string(doc.fact.kind().as_str()),
            optional(doc.fact.parent()),
            key(doc.version),
            optional(base),
            Value::Bool(base != Some(doc.version)),
            Value::Int(doc.changed_at),
            Value::Int(seq),
            Value::Bool(doc.fact.deleted()),
            optional(fields.session),
            fields.actor.map(string).unwrap_or(Value::Null),
            fields.occurred.map(Value::Int).unwrap_or(Value::Null),
            fields.status.map(string).unwrap_or(Value::Null),
            Value::Bool(fields.explicit),
            string(fields.title),
            string(fields.topic),
            string(&searchable),
            Value::Binary(content),
            Value::Bool(compressed),
            Value::Binary(digest.to_vec()),
            Value::Bool(fields.only_here),
            Value::Bool(fields.descriptive),
            string(fields.application),
        ],
    )?;
    graph::replace(conn, &Node::from_document(doc))?;
    super::entities::replace(conn, doc)?;
    super::attention::replace(conn, doc)?;
    super::timeline::replace(conn, doc)?;
    if matches!(
        doc.fact,
        Fact::Knowledge(_) | Fact::Episode(_) | Fact::Tombstone { .. }
    ) {
        conn.exec(
            "INSERT INTO index_queue(id,version,seq) VALUES($1,$2,$3)
            ON CONFLICT(id) DO UPDATE SET version=excluded.version,seq=excluded.seq",
            &[key(doc.id), key(doc.version), Value::Int(seq)],
        )?;
    }
    conn.exec("DELETE FROM capacity WHERE object_id=$1", &[key(doc.id)])?;
    if doc.fact.deleted() {
        conn.exec(
            "DELETE FROM analysis_queue WHERE event_id=$1",
            &[key(doc.id)],
        )?;
    }
    Ok(())
}
