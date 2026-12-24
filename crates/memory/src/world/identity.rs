//! Decide whether a mention identifies one object. Candidate retrieval is
//! local to the owner's library and never supplies an authorization scope.
use super::{Entity, Id};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution {
    Existing(Entity),
    Introduce(Entity),
    Unresolved,
}

impl Resolution {
    pub fn entity(self) -> Option<Entity> {
        match self {
            Self::Existing(e) | Self::Introduce(e) => Some(e),
            Self::Unresolved => None,
        }
    }

    /// Callers supply exact names and proven aliases only. A category is a
    /// hint, and must never be a tie-breaker between identical names.
    pub fn decide(
        kind: &str,
        name: &str,
        source: Option<Id>,
        candidates: &[&Entity],
        related: impl Fn(Id) -> bool,
    ) -> Self {
        let mut identified = candidates.iter().copied().filter(|e| e.identity.is_some());
        let selected = match candidates {
            [] => {
                let object = match source {
                    Some(id)
                        if !matches!(kind, "activity" | "format" | "date" | "alias")
                            && name != "本人" =>
                    {
                        Entity::introduced(kind, name, id)
                    }
                    _ => Entity::named(kind, name),
                };
                return if object.validate().is_ok() {
                    Self::Introduce(object)
                } else {
                    Self::Unresolved
                };
            }
            [only] => *only,
            _ => {
                let mut linked = candidates.iter().copied().filter(|e| related(e.id()));
                match (linked.next(), linked.next()) {
                    (Some(one), None) if one.identity.is_none() => one,
                    _ => match (identified.next(), identified.next()) {
                        // A known checkout and older unqualified references.
                        (Some(one), None) if candidates.iter().all(|e| e.anchor.is_none()) => one,
                        _ => return Self::Unresolved,
                    },
                }
            }
        };
        Self::Existing(selected.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn homonym_resolution_requires_a_unique_independent_clue() {
        let a = Entity::introduced("person", "林然", Id::new_v4());
        let b = Entity::introduced("person", "林然", Id::new_v4());
        let choose = |links: &[Id]| {
            Resolution::decide("person", "林然", None, &[&a, &b], |id| {
                links.contains(&id)
            })
        };
        assert_eq!(choose(&[]), Resolution::Unresolved);
        assert_eq!(choose(&[b.id()]), Resolution::Existing(b.clone()));
        assert_eq!(choose(&[b.id(), a.id()]), Resolution::Unresolved);
    }
}
