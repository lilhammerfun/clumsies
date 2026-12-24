//! A bounded view of current personal knowledge for the owner. Read through
//! the existing projections without invoking agent recall or creating offers.
use super::{Result, RuleError, Store, entities, lookup, store};
use clumsies_bridge::library::{
    Collection, FieldValue, GraphEdge, GraphMatches, GraphPoint, GraphSlice, GraphTarget,
    NodeField, NodeProfile, Page, Query,
};
use clumsies_memory::{
    Id,
    knowledge::Validity,
    record::{Document, Fact},
    text,
    world::{Claim, Entity, NodeAttribute},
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
            let rows = tx.rows(
                "SELECT id,version,content,digest,compressed FROM records
                 WHERE deleted=false AND kind='knowledge' AND status='active'
                 ORDER BY changed DESC,seq DESC LIMIT $1",
                &[Value::Int(OVERVIEW as i64)],
            )?;
            for row in &rows {
                view.include(&store::decode(row)?);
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
                    if !matches!(doc.fact, Fact::Knowledge(_)) {
                        return Err(RuleError::InvalidTarget.into());
                    }
                    view.selected = Some(id);
                    view.include(&doc);
                }
                GraphTarget::Experience { id } => {
                    // Sources are inspected in the detail panel, without changing the graph.
                    if !matches!(store::get(tx, id)?.fact, Fact::Experience(_)) {
                        return Err(RuleError::InvalidTarget.into());
                    }
                }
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

    fn attribute(&mut self, id: Id, claim: &Claim) {
        let Some(subject) = claim.participants.iter().find(|p| p.role == "subject") else {
            return;
        };
        let owner = &subject.entity;
        self.entity(owner);
        if self.selected == Some(id) {
            // Direct search for an attribute locates its owner and that one field.
            self.slice.profile = Some(NodeProfile {
                id: owner.id(),
                fields: vec![],
                state: None,
            });
        }
        let Some(profile) = self.slice.profile.as_mut().filter(|p| p.id == owner.id()) else {
            return;
        };
        let value = match &claim.attribute {
            Some(NodeAttribute::Label { value }) => FieldValue::Label {
                value: value.clone(),
            },
            Some(NodeAttribute::Property { name, value }) => FieldValue::Property {
                name: name.clone(),
                value: value.clone(),
            },
            None => {
                let Some(value) = owner.aliases.first() else {
                    return;
                };
                FieldValue::Alias {
                    value: value.clone(),
                }
            }
        };
        profile.fields.push(NodeField { memory: id, value });
    }

    fn include(&mut self, doc: &Document) {
        let Fact::Knowledge(k) = &doc.fact else {
            return;
        };
        let revision = k.current();
        if self.full() || revision.validity != Validity::Active {
            return;
        }
        let id = doc.id;
        let m = &revision.meaning;
        if let Some(c) = m.claim.as_deref() {
            if c.attribute.is_some() || c.predicate == "also_known_as" {
                self.attribute(id, c);
                return;
            }
            let mut seen = HashSet::new();
            let links: Vec<_> = c
                .entities()
                .filter(|(role, e)| {
                    *role != "observed_in" && e.kind != "alias" && seen.insert(e.id())
                })
                .collect();
            for (_, e) in &links {
                self.entity(e);
            }
            // A binary fact is the edge itself. More complex claims
            // and instructions retain their own selectable node.
            if !c.is_instruction()
                && links.len() == 2
                && let Some((_, subject)) = links.iter().find(|(role, _)| *role == "subject")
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
            validity: Some(revision.validity),
        });
    }
}
