//! A bounded view of current personal knowledge for the owner. Read through
//! the existing projections without invoking agent recall or creating offers.
use super::{Connection, Result, RuleError, Store, entities, lookup, store};
use clumsies_bridge::library::{
    Collection, FieldValue, GraphEdge, GraphMatches, GraphPoint, GraphSlice, GraphTarget,
    NodeField, NodeProfile, Page, Query,
};
use clumsies_memory::{
    Id,
    knowledge::Validity,
    record::{Document, Fact},
    text,
    world::{Entity, NodeAttribute},
};
use hawdb::Value;
use std::collections::HashSet;
use store::Statements;

const OVERVIEW: usize = 32;
const NEIGHBORS: usize = 24;
const MAX_POINTS: usize = 96;

impl Store {
    pub async fn graph_overview(&self) -> Result<GraphSlice> {
        self.read(|tx| {
            let mut view = View::default();
            for filter in [
                "kind='knowledge' AND status='active'",
                "kind='knowledge' AND status IN ('candidate','needs_clarification')",
                "kind='experience'",
            ] {
                let rows = tx.rows(
                    &format!(
                        "SELECT id,version,content,digest,compressed FROM records
                         WHERE deleted=false AND {filter} ORDER BY changed DESC,seq DESC LIMIT $1"
                    ),
                    &[Value::Int(OVERVIEW as i64)],
                )?;
                for row in &rows {
                    view.include(&store::decode(row)?);
                }
                if !view.slice.nodes.is_empty() {
                    break;
                }
            }
            Ok(view.slice)
        })
        .await
    }

    pub async fn graph_search(&self, mut query: Query) -> Result<GraphMatches> {
        if query.text.len() > 1024 {
            return Err(RuleError::Invalid("search length").into());
        }
        query.limit = match query.limit {
            0 => 16,
            n => n.min(40),
        };
        self.read(move |tx| {
            let names = if query.collection == Collection::Search && !query.text.trim().is_empty() {
                entities::names(tx, &query.text, query.offset, query.limit as usize)?
            } else {
                Page {
                    items: vec![],
                    next: None,
                }
            };
            let results = lookup(tx, &query)?;
            Ok(GraphMatches { names, results })
        })
        .await
    }

    pub async fn graph_neighbors(&self, focus: GraphTarget, offset: u32) -> Result<GraphSlice> {
        self.read(move |tx| {
            let mut view = View::default();
            match focus {
                GraphTarget::Entity { id } => {
                    let state = if offset == 0 {
                        store::attention::node_state(tx, id)?
                    } else {
                        None
                    };
                    view.slice.profile = Some(NodeProfile {
                        id,
                        fields: vec![],
                        state,
                    });
                    let docs = entities::active_documents(tx, id, offset, NEIGHBORS + 1)?;
                    for (count, doc) in docs.iter().enumerate() {
                        if count == NEIGHBORS || view.full() {
                            view.slice.next = Some(offset.saturating_add(count as u32));
                            break;
                        }
                        view.include(doc);
                    }
                }
                GraphTarget::Knowledge { id } => {
                    let doc = store::get(tx, id)?;
                    let Fact::Knowledge(k) = &doc.fact else {
                        return Err(RuleError::InvalidTarget.into());
                    };
                    view.selected = Some(id);
                    view.include(&doc);
                    // Keep a searched edge visible even when neither endpoint
                    // occurs in the recent overview. Never resurrect stale links.
                    if k.current().validity == Validity::Active
                        && let Some(claim) = &k.current().meaning.claim
                    {
                        let mut seen = HashSet::new();
                        for (_, entity) in claim
                            .entities()
                            .filter(|(role, e)| {
                                *role != "observed_in" && e.kind != "alias" && seen.insert(e.id())
                            })
                            .take(3)
                        {
                            for other in entities::active_documents(tx, entity.id(), 0, 6)? {
                                view.include(&other);
                            }
                        }
                    }
                }
                GraphTarget::Experience { id } => view.conversation(tx, id, offset)?,
            }
            Ok(view.slice)
        })
        .await
    }
}

#[derive(Default)]
struct View {
    slice: GraphSlice,
    selected: Option<Id>,
    documents: HashSet<Id>,
    entities: HashSet<Id>,
}

impl View {
    fn full(&self) -> bool {
        // A claim may have up to 16 participants and 12 named projects.
        self.slice.nodes.len() + 29 > MAX_POINTS
    }

    fn entity(&mut self, e: &Entity) {
        if self.entities.insert(e.id()) {
            self.slice.nodes.push(GraphPoint {
                target: GraphTarget::Entity { id: e.id() },
                label: e.name.clone(),
                category: e.kind.clone(),
                validity: None,
            });
        }
    }

    fn edge(&mut self, source: Id, target: Id, predicate: &str, memory: Id) {
        self.slice.edges.push(GraphEdge {
            source,
            target,
            predicate: predicate.into(),
            memory,
        });
    }

    fn include(&mut self, doc: &Document) {
        let id = doc.id;
        if self.full() || !self.documents.insert(id) {
            return;
        }
        match &doc.fact {
            Fact::Knowledge(k) => {
                let r = k.current();
                let m = &r.meaning;
                let current = m
                    .claim
                    .as_deref()
                    .filter(|_| r.validity == Validity::Active);
                let mut links = Vec::new();
                if let Some(c) = current {
                    let mut seen = HashSet::new();
                    links.extend(c.entities().filter(|(role, e)| {
                        *role != "observed_in" && e.kind != "alias" && seen.insert(e.id())
                    }));
                    for (_, e) in &links {
                        self.entity(e);
                    }
                    if let Some(profile) = &mut self.slice.profile
                        && let Some((_, subject)) = links
                            .iter()
                            .find(|(role, e)| *role == "subject" && e.id() == profile.id)
                    {
                        let value = match &c.attribute {
                            Some(NodeAttribute::Label { value }) => Some(FieldValue::Label {
                                value: value.clone(),
                            }),
                            Some(NodeAttribute::Property { name, value }) => {
                                Some(FieldValue::Property {
                                    name: name.clone(),
                                    value: value.clone(),
                                })
                            }
                            None if c.predicate == "also_known_as" => {
                                subject.aliases.first().map(|value| FieldValue::Alias {
                                    value: value.clone(),
                                })
                            }
                            None => None,
                        };
                        if let Some(value) = value {
                            profile.fields.push(NodeField { memory: id, value });
                        }
                    }
                    // A scalar belongs to the subject. Keep its source
                    // selectable when opened directly from a search result.
                    if (c.attribute.is_some() || c.predicate == "also_known_as")
                        && self.selected != Some(id)
                    {
                        return;
                    }
                    // A binary fact is the edge itself. More complex claims
                    // and instructions retain their own selectable node.
                    if !c.is_instruction()
                        && links.len() == 2
                        && let Some((_, subject)) =
                            links.iter().find(|(role, _)| *role == "subject")
                        && let Some((_, object)) = links.iter().find(|(role, _)| *role == "object")
                    {
                        self.edge(subject.id(), object.id(), &c.predicate, id);
                        return;
                    }
                    for (role, e) in &links {
                        if *role == "subject" {
                            self.edge(e.id(), id, &c.predicate, id)
                        } else {
                            self.edge(id, e.id(), role, id)
                        }
                    }
                }
                self.slice.nodes.push(GraphPoint {
                    target: GraphTarget::Knowledge { id },
                    label: text::short(&m.title, 120),
                    category: m.topic.clone(),
                    validity: Some(r.validity),
                });
            }
            Fact::Experience(e) => self.slice.nodes.push(GraphPoint {
                target: GraphTarget::Experience { id },
                label: text::short(&e.goal, 120),
                category: e.host.clone(),
                validity: None,
            }),
            _ => {}
        }
    }

    fn conversation(&mut self, tx: &mut Connection, id: Id, offset: u32) -> Result<()> {
        let doc = store::get(tx, id)?;
        if !matches!(doc.fact, Fact::Experience(_)) {
            return Err(RuleError::InvalidTarget.into());
        }
        self.include(&doc);
        let related = super::detail::related(tx, &doc, offset)?;
        self.slice.next = related.next;
        for link in related.items {
            let m = link.item;
            if m.validity == Some(Validity::Revoked) {
                continue;
            }
            self.slice.nodes.push(GraphPoint {
                target: GraphTarget::Knowledge { id: m.id },
                label: text::short(&m.title, 120),
                category: m.topic,
                validity: m.validity,
            });
            self.edge(m.id, id, "source", m.id);
        }
        Ok(())
    }
}
