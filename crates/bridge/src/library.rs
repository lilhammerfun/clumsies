//! Read models contain only the requested slice. Source text is accessed
//! separately, by observation and opaque version.
use clumsies_memory::{
    Id, Timestamp,
    experience::{Episode, Observation},
    feedback::{Feedback, Response},
    knowledge::{Origin, Relation, Validity},
    recall::Record,
    record::{Document, Kind},
    retention::{Decision, Form},
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Collection {
    #[default]
    Memories,
    Inferred,
    Explicit,
    Revoked,
    Experiences,
    Search,
    Activity,
    Portrait,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Query {
    pub collection: Collection,
    pub text: String,
    pub offset: u32,
    pub limit: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: Id,
    pub version: Id,
    pub kind: Kind,
    pub title: String,
    pub description: String,
    pub topic: String,
    pub at: Timestamp,
    pub previous: Option<String>,
    pub scope: Option<String>,
    pub only_here: bool,
    pub origin: Option<Origin>,
    pub validity: Option<Validity>,
    pub protected: bool,
    pub support: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next: Option<u32>,
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Full,
    Partial,
    NotCollected,
    Discarded,
    NotOnDevice,
    Damaged,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub id: Id,
    pub version: Id,
    pub observation: Observation,
    pub availability: Availability,
    pub original_version: Option<Id>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourcePage {
    pub event: Id,
    pub version: Option<Id>,
    pub availability: Availability,
    pub text: Option<String>,
    pub next: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Link {
    pub item: Item,
    pub relation: Option<Relation>,
    pub event: Option<Id>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Detail {
    pub document: Document,
    pub episode: Option<Episode>,
    pub related: Page<Link>,
    pub observations: Page<Event>,
    pub recalls: Page<Record>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Receipt {
    pub event: Id,
    pub experience: Id,
    pub duplicate: bool,
    pub feedback: Vec<Feedback>,
    pub response: Response,
    pub affected: Vec<Id>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Assessment {
    pub id: Id,
    pub version: Id,
    pub form: Form,
    pub decision: Decision,
    pub budget_ms: u32,
    pub success: u32,
    pub misses: u32,
    pub inconclusive: u32,
    pub released: bool,
}

/// Resolve the exact references a host received without retaining another
/// copy of deleted evidence. Changed items lead to their current detail.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Provided {
    pub reference: clumsies_memory::recall::Reference,
    pub item: Option<Item>,
    pub changed: bool,
    pub adopted: Option<bool>,
}
