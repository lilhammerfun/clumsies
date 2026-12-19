//! Match mentions against the owner's known entities. A workspace is one
//! observation about a conversation, never a separate library or a grant.
mod mentions;
mod query;
pub(super) use mentions::{contains_name, locate};
mod recognize;
mod statements;
mod temporal;

use super::{
    Result,
    store::{Connection, entities},
};
use aho_corasick::{AhoCorasick, MatchKind};
use clumsies_memory::{
    Id,
    formation::Suggestion,
    world::{Entity, ProjectScope, Resolution, name_key},
};
pub(super) use query::relation_terms;
pub(super) use statements::{assertion, environment, project_label, supports_attribute};
use std::collections::{BTreeMap, BTreeSet};
pub(super) use temporal::{closes, expired_before};

#[derive(Default)]
pub(super) struct Catalog {
    by_name: BTreeMap<String, Vec<Entity>>,
    matcher: Option<AhoCorasick>,
    labels: Vec<String>,
    overflow: bool,
    source: Option<Id>,
    neighbours: BTreeMap<Id, BTreeSet<Id>>,
}

impl Catalog {
    pub fn load(tx: &mut Connection, text: &str, place: Option<&Entity>) -> Result<Self> {
        Self::lookup(tx, text, place, None)
    }

    fn lookup(
        tx: &mut Connection,
        text: &str,
        place: Option<&Entity>,
        source: Option<Id>,
    ) -> Result<Self> {
        let lookup = match place {
            Some(p) => format!("{} {}", p.name, text),
            None => text.to_string(),
        };
        let values = entities::names(tx, &lookup, source.is_some())?;
        let overflow = values.is_none();
        let mut by_name = BTreeMap::<String, Vec<Entity>>::new();
        for (label, entity) in values
            .into_iter()
            .flatten()
            .chain(place.map(|e| (name_key(&e.name), e.clone())))
        {
            let entries = by_name.entry(label).or_default();
            if !entries.iter().any(|prior| prior.id() == entity.id()) {
                entries.push(entity);
            }
        }
        // A plain checkout hint must not duplicate a named and already
        // bound object. Two different upstream fingerprints stay separate.
        for entities in by_name.values_mut() {
            if entities
                .iter()
                .any(|e| e.kind == "project" && e.anchor.is_some())
            {
                entities
                    .retain(|e| e.kind != "project" || e.identity.is_some() || e.anchor.is_some());
            }
        }
        let labels: Vec<String> = by_name.keys().cloned().collect();
        let matcher = if labels.is_empty() {
            None
        } else {
            Some(
                AhoCorasick::builder()
                    .match_kind(MatchKind::LeftmostLongest)
                    .build(&labels)
                    .map_err(|_| super::Error::Integrity)?,
            )
        };
        Ok(Self {
            by_name,
            matcher,
            labels,
            overflow,
            source,
            neighbours: BTreeMap::new(),
        })
    }

    /// Only an observed assertion may allocate a new persistent reference.
    /// Load bounded contextual evidence solely for actual name collisions.
    pub fn for_source(
        tx: &mut Connection,
        text: &str,
        place: Option<&Entity>,
        source: Id,
    ) -> Result<Self> {
        let mut catalog = Self::lookup(tx, text, place, Some(source))?;
        let ambiguous = catalog
            .matches(text)
            .into_iter()
            .filter_map(|name| catalog.by_name.get(name))
            .filter(|values| values.len() > 1)
            .flatten()
            .map(Entity::id)
            .collect::<BTreeSet<_>>();
        if ambiguous.len() <= 12 {
            for id in ambiguous {
                catalog.neighbours.insert(id, entities::neighbours(tx, id)?);
            }
        }
        Ok(catalog)
    }

    fn candidates(&self, kind: &str, name: &str) -> Vec<&Entity> {
        self.by_name
            .get(&name_key(name))
            .into_iter()
            .flatten()
            .filter(|e| e.kind == kind)
            .collect()
    }

    pub fn has_collision(&self, text: &str) -> bool {
        self.matches(text)
            .iter()
            .any(|name| self.by_name[*name].len() > 1)
    }

    /// Narrow one ambiguous spelling for one assertion. No global alias or
    /// preference is created by a clarification.
    pub fn distinguish(&mut self, name: &str, id: Id) -> bool {
        let Some(objects) = self.by_name.get_mut(&name_key(name)) else {
            return false;
        };
        if !objects.iter().any(|e| e.id() == id) {
            return false;
        }
        objects.retain(|e| e.id() == id);
        true
    }

    pub fn unique(&self, name: &str) -> Option<&Entity> {
        match self.by_name.get(&name_key(name))?.as_slice() {
            [one] if !self.overflow => Some(one),
            _ => None,
        }
    }

    /// A single identified entity may also have a name-only reference
    /// recorded before its checkout was seen. Two strong identities make
    /// a bare name ambiguous; never pick the most recent one.
    pub fn resolve(&self, kind: &str, name: &str) -> Option<Entity> {
        self.resolve_endpoint(kind, name, None)
    }

    pub fn resolve_endpoint(&self, kind: &str, name: &str, other: Option<&str>) -> Option<Entity> {
        if self.overflow {
            return None;
        }
        let mut existing = self.candidates(kind, name);
        if other.is_some() && !matches!(kind, "alias" | "activity" | "date" | "format") {
            // A model may describe an existing technology as a framework.
            // Only an explicit project binding can authorize a project rule.
            if let Some(values) = self.by_name.get(&name_key(name)) {
                existing = values
                    .iter()
                    .filter(|e| !matches!(e.kind.as_str(), "activity" | "date" | "format"))
                    .collect();
            }
        }
        let clue = other
            .and_then(|s| self.by_name.get(&name_key(s)))
            .and_then(|entities| match entities.as_slice() {
                [one] => Some(one.id()),
                _ => None,
            });
        let entity = Resolution::decide(kind, name, self.source, &existing, |id| {
            clue.is_some_and(|other| {
                self.neighbours
                    .get(&id)
                    .is_some_and(|ids| ids.contains(&other))
            })
        })
        .entity()?;
        entity.validate().ok()?;
        if entity.kind == "project" || (kind == "project" && other.is_none()) {
            entity.validate_project().ok()?;
        }
        Some(entity)
    }

    fn matches<'a>(&'a self, text: &str) -> Vec<&'a str> {
        let Some(matcher) = &self.matcher else {
            return vec![];
        };
        let text = name_key(text);
        let mut labels = Vec::new();
        for m in matcher.find_iter(&text) {
            let Some(label) = self.labels.get(m.pattern().as_usize()) else {
                continue;
            };
            if (label.starts_with(mentions::token) && text[..m.start()].ends_with(mentions::token))
                || (label.ends_with(mentions::token)
                    && text[m.end()..].starts_with(mentions::token))
            {
                continue;
            }
            if !labels.contains(&label.as_str()) {
                labels.push(label.as_str());
            }
            if labels.len() >= 32 {
                break;
            }
        }
        labels
    }

    pub fn mentions(&self, text: &str) -> Vec<Entity> {
        let mut found = BTreeMap::new();
        for label in self.matches(text) {
            if let Some(entity) = self.unique(label) {
                found.insert(entity.id(), entity.clone());
            }
        }
        for name in recognize::named_projects(text) {
            if let Some(project) = self.resolve("project", &name) {
                found.insert(project.id(), project);
            }
        }
        found.into_values().take(32).collect()
    }

    pub(in crate::personal) fn application(
        &self,
        text: &str,
        place: Option<&Entity>,
        writing: bool,
    ) -> ProjectScope {
        if recognize::universal(text) {
            return ProjectScope::AllProjects;
        }
        let named = recognize::named_projects(text);
        let named_here = named.iter().any(|s| text.contains(&format!("{s}这个项目")));
        if !named_here && let Some(cue) = recognize::here(text) {
            return match place {
                Some(p) if p.identity.is_some() => ProjectScope::Projects {
                    projects: vec![p.clone()],
                },
                Some(p) if let Some(entity) = self.resolve("project", &p.name) => {
                    ProjectScope::Projects {
                        projects: vec![entity],
                    }
                }
                _ => ProjectScope::Unresolved { cue: cue.into() },
            };
        }
        let named: Vec<_> = named
            .into_iter()
            .filter(|name| {
                !recognize::illustration(text, name)
                    && (!writing || recognize::qualifies(text, &name_key(name)))
            })
            .collect();
        let labels: Vec<_> = if !named.is_empty() {
            named
        } else {
            self.matches(text)
                .into_iter()
                .filter(|label| {
                    !self.candidates("project", label).is_empty()
                        && !recognize::illustration(text, label)
                        && (!writing || recognize::qualifies(text, label))
                })
                .map(str::to_owned)
                .collect()
        };
        let mut projects = BTreeMap::new();
        for name in labels {
            let Some(entity) = self.resolve("project", &name) else {
                return ProjectScope::Unresolved {
                    cue: clumsies_memory::text::short(&name, 48),
                };
            };
            projects.insert(entity.id(), entity);
        }
        if projects.is_empty() {
            ProjectScope::Unspecified {
                observed_in: place.cloned(),
            }
        } else if projects.len() > ProjectScope::MAX_PROJECTS {
            ProjectScope::Unresolved {
                cue: "多个项目".into(),
            }
        } else {
            ProjectScope::Projects {
                projects: projects.into_values().collect(),
            }
        }
    }

    pub fn understand(&self, text: &str, place: Option<&Entity>) -> Vec<Suggestion> {
        statements::extract(self, text, place)
    }

    pub fn focus(&self, text: &str, place: Option<&Entity>) -> Focus {
        let application = self.application(text, place, false);
        let mut focus = Focus::default();
        if matches!(application, ProjectScope::Unresolved { .. }) || self.overflow {
            focus.ambiguous = true;
        }
        focus.explicit = matches!(application, ProjectScope::Projects { .. });
        for project in application.projects() {
            focus.projects.insert(project.id());
            // Only bridge an unambiguous name to its sole repository identity.
            let candidates = self.candidates("project", &project.name);
            if candidates.iter().filter(|p| p.identity.is_some()).count() <= 1 {
                focus
                    .projects
                    .extend(candidates.into_iter().map(|p| p.id()));
            } else if project.identity.is_none() {
                focus.ambiguous = true;
            }
        }
        focus.multiple = application.projects().len() > 1;
        let lower = text.to_lowercase();
        let path = query::split_path(&lower).filter(|_| !focus.explicit && !focus.ambiguous);
        let anchor = path.map_or(text, |(first, _)| first);
        if query::personal(anchor) {
            focus.mentioned.insert(Entity::named("person", "本人").id());
        }
        for label in self.matches(text) {
            if self.candidates("project", label).is_empty() {
                continue;
            }
            focus.project_labels.push(label.to_owned());
            if recognize::illustration(text, label)
                && let Some(project) = self.resolve("project", label)
            {
                focus.illustrations.insert(project.id());
            }
        }
        for entity in self.mentions(anchor) {
            if !matches!(
                entity.kind.as_str(),
                "project" | "activity" | "format" | "date"
            ) && entity.name != "本人"
            {
                focus.mentioned.insert(entity.id());
            }
        }
        if let Some((first, last)) = path
            && !focus.mentioned.is_empty()
        {
            focus.indirect = true;
            focus.links = query::predicates(first);
            focus.requested = query::predicates(last);
        } else {
            focus.across = !focus.explicit && !focus.ambiguous && query::across(&lower);
            focus.requested = query::predicates(&lower);
        }
        focus
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Focus {
    pub projects: BTreeSet<Id>,
    pub mentioned: BTreeSet<Id>,
    pub illustrations: BTreeSet<Id>,
    project_labels: Vec<String>,
    pub ambiguous: bool,
    pub explicit: bool,
    pub multiple: bool,
    pub indirect: bool,
    pub across: bool,
    pub links: Vec<&'static str>,
    pub requested: Vec<&'static str>,
    pub paths: BTreeMap<Id, clumsies_memory::recall::Reference>,
}
impl Focus {
    pub fn overview(&self, query: &str) -> bool {
        self.explicit
            && clumsies_memory::text::contains_any(
                query,
                &[
                    "情况",
                    "介绍",
                    "了解",
                    "概览",
                    "资料",
                    "什么项目",
                    "概述",
                    "overview",
                    "tell me about",
                ],
            )
    }

    /// The same project or generic verb occurs in many unrelated claims.
    /// Only use the remaining words for the lexical fallback. The relation
    /// index is consulted separately, including when no words remain.
    pub fn fallback_terms(&self, goal: &str) -> BTreeSet<String> {
        let mut content = name_key(goal);
        for project in &self.project_labels {
            content = content.replace(project, " ");
        }
        query::relation_terms(&content)
    }

    pub fn accepts(&self, scope: &ProjectScope, instruction: bool) -> bool {
        match scope {
            ProjectScope::AllProjects => true,
            ProjectScope::Unresolved { .. } => false,
            _ if self.ambiguous || self.across || (instruction && self.multiple) => false,
            ProjectScope::Unspecified { observed_in: None } => self.projects.is_empty(),
            ProjectScope::Unspecified {
                observed_in: Some(p),
            } => self.projects.contains(&p.id()),
            ProjectScope::Projects { projects } => {
                projects.iter().any(|p| self.projects.contains(&p.id()))
            }
        }
    }
}
