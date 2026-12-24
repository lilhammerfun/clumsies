//! Small, discardable projection. Only the current meaning and the episode
//! summary are vectorized. Raw bytes stay in separate HawDB records.
use clumsies_memory::{
    Id,
    knowledge::Validity,
    record::{Document, Fact},
    stable_id, text,
};
use std::collections::BTreeSet;

#[derive(Clone)]
pub(in crate::personal) struct Node {
    pub id: Id,
    pub version: Id,
    pub kind: &'static str,
    pub title: String,
    pub content: String,
    pub importance: f64,
    pub edges: BTreeSet<(&'static str, Id)>,
    pub children: Vec<Node>,
    pub deleted: bool,
}

impl Node {
    fn blank(id: Id, version: Id, kind: &'static str) -> Self {
        Self {
            id,
            version,
            kind,
            title: String::new(),
            content: String::new(),
            importance: 0.,
            edges: BTreeSet::new(),
            children: Vec::new(),
            deleted: false,
        }
    }
    pub fn tokens(&self) -> String {
        text::terms(&self.content)
            .into_iter()
            .collect::<Vec<_>>()
            .join(" ")
    }
    pub fn from_document(doc: &Document) -> Self {
        let mut node = Self::blank(doc.id, doc.version, doc.fact.kind().as_str());
        node.edges.extend(doc.fact.edges());
        match &doc.fact {
            Fact::Observation(o) => {
                for (index, f) in o.feedback.iter().enumerate() {
                    let id = stable_id("feedback", &[&doc.id.to_string(), &index.to_string()]);
                    let mut part = Self::blank(id, doc.version, "feedback");
                    part.importance = f64::from(f.intensity) / 100.;
                    part.title = format!("{:?} {:?} {:?}", f.target, f.assessment, f.emotion);
                    if let Some(action) = f.action {
                        part.edges.insert(("evaluates", action));
                    }
                    node.edges.insert(("has_feedback", id));
                    node.children.push(part);
                }
            }
            Fact::Knowledge(k) => {
                let r = k.current();
                node.importance = if r.origin.is_explicit()
                    && r.meaning.claim.as_ref().is_none_or(|c| c.is_instruction())
                {
                    1.
                } else {
                    r.confidence * k.retention().strength
                };
                if r.validity != Validity::Revoked {
                    node.title = r.meaning.title.clone();
                    node.content = r.meaning.index_text();
                }
                for revision in k.history().iter().chain([r]) {
                    let mut child = Self::blank(revision.id, doc.version, "revision");
                    child.title = format!("{:?}", revision.validity);
                    if let Some(id) = revision.supersedes {
                        child.edges.insert(("supersedes", id));
                    }
                    child.edges.extend(
                        revision
                            .evidence
                            .iter()
                            .map(|e| ("based_on", e.observation)),
                    );
                    node.edges.insert((
                        if revision.id == r.id {
                            "current"
                        } else {
                            "previous"
                        },
                        revision.id,
                    ));
                    node.children.push(child);
                }
            }
            Fact::Episode(e) => {
                node.importance = e.retention.strength;
                node.title = e.goal.clone();
                node.content = e.summary();
            }
            Fact::Tombstone { .. } => node.deleted = true,
            Fact::Original(_) | Fact::Experience(_) => {}
        }
        node
    }
}
