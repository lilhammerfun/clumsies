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
    salience::MemoryState,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Collection {
    #[default]
    Memories,
    AboutMe,
    Facts,
    Instructions,
    Pending,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application: Option<clumsies_memory::world::ProjectScope>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub predicate: Option<String>,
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
/// Opaque identity is local to the account. Display names are not unique.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Subject {
    pub id: Id,
    pub name: String,
    pub kind: String,
}

impl From<&clumsies_memory::world::Entity> for Subject {
    fn from(entity: &clumsies_memory::world::Entity) -> Self {
        Self {
            id: entity.id(),
            name: entity.name.clone(),
            kind: entity.kind.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParticipantLink {
    pub role: String,
    pub subject: Subject,
}

/// Entity identities and document identities are different namespaces.
/// A binary statement can be selected by its document ID on an edge.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GraphTarget {
    Entity { id: Id },
    Knowledge { id: Id },
    Experience { id: Id },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphPoint {
    pub target: GraphTarget,
    pub label: String,
    pub category: String,
    pub validity: Option<Validity>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub source: Id,
    pub target: Id,
    pub predicate: String,
    pub memory: Id,
}

/// The point carries the primary name and category. Every additional
/// field can be inspected or corrected through its own knowledge record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeField {
    pub memory: Id,
    #[serde(flatten)]
    pub value: FieldValue,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FieldValue {
    Label { value: String },
    Alias { value: String },
    Property { name: String, value: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeProfile {
    pub id: Id,
    pub fields: Vec<NodeField>,
    pub state: Option<MemoryState>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct GraphSlice {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<NodeProfile>,
    pub nodes: Vec<GraphPoint>,
    pub edges: Vec<GraphEdge>,
    pub next: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphMatches {
    pub names: Page<Subject>,
    pub results: Page<Item>,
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
pub struct Connection {
    pub entity: clumsies_memory::world::Entity,
    pub item: Item,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Detail {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<MemoryState>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<Connection>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<clumsies_memory::world::Entity>,
    pub document: Document,
    pub participants: Vec<ParticipantLink>,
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

/// Content resolved from retained records only. A missing revision must not
/// be replaced by today's wording, even when the item still exists.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfferedContent {
    pub text: String,
    pub historical: bool,
    pub partial: bool,
    pub scope: Option<String>,
    pub application: Option<clumsies_memory::world::ProjectScope>,
    pub only_here: bool,
    pub conditions: Vec<Vec<String>>,
    pub exceptions: Vec<String>,
    pub via: Option<clumsies_memory::recall::Reference>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Provided {
    pub reference: clumsies_memory::recall::Reference,
    pub item: Option<Item>,
    #[serde(default)]
    pub content: Option<OfferedContent>,
    pub changed: bool,
    pub adopted: Option<bool>,
}
