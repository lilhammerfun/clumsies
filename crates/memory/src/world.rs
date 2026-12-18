//! A statement is an n-ary relation. Its participants and applicability belong
//! to the statement, while where and when it was heard belong to its evidence.
//! Entity names are descriptions, never authorization or account identifiers.
mod identity;
use crate::{Id, RuleError, stable_id};
pub use identity::Resolution;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use unicode_normalization::UnicodeNormalization;

/// Half-open character offsets in the original user message, in the same
/// units as source pagination. The index addresses a participant in the
/// supported revision, so a later identity correction can keep the span.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Mention {
    pub participant: usize,
    pub start: u32,
    pub end: u32,
}

/// Keep meaningful punctuation (C, C++, C#); search tokenization is lossy.
pub fn name_key(value: &str) -> String {
    value
        .nfkc()
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

fn label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 256
        && s.trim() == s
        && !s.chars().any(char::is_control)
        && s.chars().any(char::is_alphanumeric)
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Entity {
    /// Open vocabulary: project, person, technology, organization, activity, ...
    pub kind: String,
    pub name: String,
    /// An opaque upstream identity distinguishes two entities of the same name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<Id>,
    /// Local reference allocated when a mention introduces an object. Kept
    /// separate from a host's optional, authoritative checkout fingerprint.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
}

impl Entity {
    pub fn named(kind: &str, name: &str) -> Self {
        Self {
            kind: kind.into(),
            name: name.trim().into(),
            identity: None,
            anchor: None,
            aliases: Vec::new(),
        }
    }
    pub fn project(name: &str) -> Self {
        Self::named("project", name)
    }
    pub fn id(&self) -> Id {
        self.anchor.unwrap_or_else(|| self.legacy_id())
    }

    // Existing personal libraries and unbound host references use the v8
    // key. Upgrading a client must not silently change their graph links.
    fn legacy_id(&self) -> Id {
        match self.identity {
            Some(id) => stable_id("identified-entity", &[&self.kind, &id.to_string()]),
            None => stable_id("named-entity", &[&self.kind, &name_key(&self.name)]),
        }
    }

    /// The source key and original spelling only seed the *first* binding.
    /// Later mentions carry the saved id through changes of name and kind.
    pub fn introduced(kind: &str, name: &str, observation: Id) -> Self {
        Self {
            anchor: Some(stable_id(
                "first-mention",
                &[&observation.to_string(), &name_key(name)],
            )),
            ..Self::named(kind, name)
        }
    }

    /// Preserve a legacy name-derived id before changing its metadata.
    pub fn freeze(&mut self) {
        if self.identity.is_none() {
            self.anchor = Some(self.id());
        }
    }
    pub fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.name.as_str()).chain(self.aliases.iter().map(String::as_str))
    }
    pub fn validate(&self) -> Result<(), RuleError> {
        if !identifier(&self.kind)
            || self.identity.is_some_and(|i| i.is_nil())
            || self
                .anchor
                .is_some_and(|id| id.is_nil() || self.identity.is_some())
            || self.aliases.len() > 12
            || self.names().any(|name| !label(name))
            || self.names().map(name_key).collect::<BTreeSet<_>>().len() != 1 + self.aliases.len()
        {
            return Err(RuleError::Invalid("entity or aliases"));
        }
        Ok(())
    }
    pub fn validate_project(&self) -> Result<(), RuleError> {
        self.validate()?;
        if self.kind != "project" || self.names().any(|name| name.contains(['/', '\\', '@'])) {
            return Err(RuleError::Invalid("project identity"));
        }
        Ok(())
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Participant {
    pub role: String,
    pub entity: Entity,
}

impl Participant {
    pub fn new(role: &str, entity: Entity) -> Self {
        Self {
            role: role.into(),
            entity,
        }
    }
}

/// An absent qualifier does not assert universality. A contextual match may
/// supply a clue, but must not silently turn it into a rule for other projects.
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProjectScope {
    Unspecified {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        observed_in: Option<Entity>,
    },
    Projects {
        projects: Vec<Entity>,
    },
    AllProjects,
    Unresolved {
        cue: String,
    },
}

impl Default for ProjectScope {
    fn default() -> Self {
        Self::Unspecified { observed_in: None }
    }
}

impl ProjectScope {
    pub const MAX_PROJECTS: usize = 12;

    pub fn validate(&self) -> Result<(), RuleError> {
        match self {
            Self::Unspecified {
                observed_in: Some(place),
            } => place.validate_project()?,
            Self::Projects { projects } => {
                if projects.is_empty()
                    || projects.len() > Self::MAX_PROJECTS
                    || projects
                        .iter()
                        .map(Entity::id)
                        .collect::<BTreeSet<_>>()
                        .len()
                        != projects.len()
                {
                    return Err(RuleError::Invalid("project participants"));
                }
                for entity in projects {
                    entity.validate_project()?;
                }
            }
            Self::Unresolved { cue } if !label(cue) => {
                return Err(RuleError::Invalid("unresolved reference"));
            }
            _ => {}
        }
        Ok(())
    }

    pub fn projects(&self) -> &[Entity] {
        match self {
            Self::Projects { projects } => projects,
            Self::Unspecified {
                observed_in: Some(place),
            } => std::slice::from_ref(place),
            _ => &[],
        }
    }
    pub fn role(&self) -> &'static str {
        match self {
            Self::Projects { .. } => "applies_to",
            _ => "observed_in",
        }
    }
    pub fn key(&self) -> String {
        match self {
            Self::AllProjects => "all".into(),
            Self::Unresolved { cue } => format!("unresolved:{}", name_key(cue)),
            _ => {
                let mut ids: Vec<_> = self.projects().iter().map(|p| p.id().to_string()).collect();
                ids.sort();
                format!("{}:{}", self.role(), ids.join(","))
            }
        }
    }

    pub fn display(&self) -> String {
        match self {
            Self::AllProjects => "所有项目".into(),
            Self::Unresolved { cue } => format!("项目待确认（{cue}）"),
            Self::Unspecified {
                observed_in: Some(place),
            } => format!("在{}提到，适用项目未指定", place.name),
            Self::Unspecified { .. } => "适用项目未指定".into(),
            Self::Projects { projects } => projects
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join("、"),
        }
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NodeAttribute {
    Label { value: String },
    Property { name: String, value: String },
}

impl NodeAttribute {
    pub fn predicate(&self) -> &'static str {
        match self {
            Self::Label { .. } => "has_label",
            Self::Property { .. } => "has_property",
        }
    }

    fn validate(&self) -> bool {
        match self {
            Self::Label { value } => label(value) && value.chars().count() <= 32,
            Self::Property { name, value } => {
                label(name) && name.chars().count() <= 40 && label(value)
            }
        }
    }
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    /// One independently sourced annotation on a single subject.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribute: Option<NodeAttribute>,
    /// Relation label in an open vocabulary, for example uses or develops.
    pub predicate: String,
    pub participants: Vec<Participant>,
    #[serde(default)]
    pub application: ProjectScope,
}

impl Claim {
    pub const MAX_PARTICIPANTS: usize = 16;

    pub fn validate(&self) -> Result<(), RuleError> {
        self.application.validate()?;
        if let Some(attribute) = &self.attribute {
            if !attribute.validate()
                || self.predicate != attribute.predicate()
                || self.participants.len() != 1
                || !self.participants[0].entity.aliases.is_empty()
            {
                return Err(RuleError::Invalid("node attribute"));
            }
        } else if matches!(self.predicate.as_str(), "has_label" | "has_property") {
            return Err(RuleError::Invalid("missing node attribute"));
        }
        if !identifier(&self.predicate)
            || self.participants.is_empty()
            || self.participants.len() > Self::MAX_PARTICIPANTS
        {
            return Err(RuleError::Invalid("relation or participants"));
        }
        let mut seen = BTreeSet::new();
        for p in &self.participants {
            if !identifier(&p.role)
                || matches!(p.role.as_str(), "applies_to" | "observed_in" | "mentions")
                || !seen.insert((&p.role, p.entity.id()))
            {
                return Err(RuleError::Invalid("participant role"));
            }
            if p.entity.kind == "project" {
                p.entity.validate_project()?;
            } else {
                p.entity.validate()?;
            }
        }
        if !self.participants.iter().any(|p| p.role == "subject") {
            return Err(RuleError::Invalid("relation subject"));
        }
        Ok(())
    }
    pub fn entities(&self) -> impl Iterator<Item = (&str, &Entity)> {
        self.participants
            .iter()
            .map(|p| (p.role.as_str(), &p.entity))
            .chain(
                self.application
                    .projects()
                    .iter()
                    .map(|p| (self.application.role(), p)),
            )
    }
    pub fn key(&self) -> String {
        let mut parts: Vec<_> = self
            .participants
            .iter()
            .map(|p| format!("{}:{}", p.role, p.entity.id()))
            .collect();
        parts.sort();
        // New aliases are scalar values, not separate objects. Old two-end
        // claims keep their original keys and remain independently readable.
        if self.predicate == "also_known_as"
            && self.participants.len() == 1
            && let Some(alias) = self.participants[0].entity.aliases.first()
        {
            parts.push(format!(
                "alias:{}",
                stable_id("entity-alias", &[&name_key(alias)])
            ));
        }
        if let Some(attribute) = &self.attribute {
            // Length-delimited fields keep user punctuation out of the key grammar.
            let (name, value) = match attribute {
                NodeAttribute::Label { value } => ("", name_key(value)),
                NodeAttribute::Property { name, value } => (name.as_str(), value.clone()),
            };
            parts.push(format!(
                "attribute:{}",
                stable_id("node-attribute", &[&name_key(name), &value])
            ));
        }
        format!(
            "{}|{}|{}",
            self.predicate,
            self.application.key(),
            parts.join(",")
        )
    }
    pub fn index_text(&self) -> String {
        let mut words = vec![self.predicate.as_str()];
        match &self.attribute {
            Some(NodeAttribute::Label { value }) => words.push(value),
            Some(NodeAttribute::Property { name, value }) => {
                words.extend([name.as_str(), value.as_str()])
            }
            None => {}
        }
        for (_, entity) in self.entities() {
            words.extend(entity.names());
        }
        words.join(" ")
    }
    pub fn is_instruction(&self) -> bool {
        matches!(
            self.predicate.as_str(),
            "prefers" | "requests" | "avoids" | "principle"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_bound_object_survives_new_labels_and_homonyms_remain_distinct() {
        let source = Id::new_v4();
        let mut node = Entity::introduced("technology", "Tauri", source);
        let id = node.id();
        assert_eq!(
            id,
            Entity::introduced("framework", "Ｔａｕｒｉ", source).id()
        );
        assert_ne!(
            id,
            Entity::introduced("technology", "Tauri", Id::new_v4()).id()
        );
        node.name = "Desktop SDK".into();
        node.kind = "framework".into();
        assert_eq!(id, node.id());
        let mut legacy = Entity::named("technology", "Tauri");
        let previous = legacy.id();
        legacy.freeze();
        legacy.name = "Desktop SDK".into();
        assert_eq!(previous, legacy.id());
    }
    #[test]
    fn identity_is_separate_from_label_role_and_provenance() {
        let mut a = Entity::project("Clumsies");
        assert_eq!(a.id(), Entity::project("ＣＬＵＭＳＩＥＳ").id());
        assert_ne!(a.id(), Entity::named("company", "Clumsies").id());
        assert_ne!(
            Entity::named("technology", "C").id(),
            Entity::named("technology", "C++").id()
        );
        let before = a.id();
        a.aliases.push("小笨蛋".into());
        assert_eq!(before, a.id());
        let mut b = a.clone();
        b.identity = Some(Id::new_v4());
        assert_ne!(a.id(), b.id());
        let specified = ProjectScope::Projects {
            projects: vec![a.clone()],
        };
        let heard = ProjectScope::Unspecified {
            observed_in: Some(a),
        };
        assert_ne!(specified.key(), heard.key());
        assert_ne!(heard.key(), ProjectScope::AllProjects.key());
        assert!(
            Entity::project("/private/secret")
                .validate_project()
                .is_err()
        );
    }
}
