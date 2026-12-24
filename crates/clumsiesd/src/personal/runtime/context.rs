//! A small per-login window of references for synchronous host hooks.
//! It never supplies a hit. Selection, scope and revision checks run again
//! on every prompt. Eviction simply makes the next delivery self-contained.
use clumsies_memory::{
    Id,
    feedback::Response,
    recall::{Outcome, Reference, Representation},
};
use std::collections::VecDeque;

const MAX_SESSIONS: usize = 128;

#[derive(Default)]
pub(super) struct HookContext(VecDeque<Frame>);

struct Frame {
    session: Id,
    settings: Id,
    recall: Id,
    written: bool,
    references: Vec<Reference>,
}

impl HookContext {
    pub fn reset(&mut self, session: Id) {
        self.0.retain(|entry| entry.session != session);
    }

    pub fn written(&mut self, session: Id, recall: Id) {
        // A late receipt cannot restore an evicted, superseded or reset frame.
        if let Some(frame) = self
            .0
            .iter_mut()
            .find(|f| f.session == session && f.recall == recall)
        {
            frame.written = true;
        }
    }

    pub fn update(&mut self, settings: Id, outcome: &Outcome) -> Vec<Reference> {
        let record = &outcome.record;
        if record.response != Response::Normal {
            self.reset(record.session);
            return vec![];
        }
        // An explicit history request, a quotation, and a one-off decision
        // each need their full meaning on the turn that requested them.
        let references: Vec<_> = outcome
            .hits
            .iter()
            .filter(|hit| {
                hit.reference.form == Representation::Knowledge
                    && hit.via.is_none()
                    && !hit.historical
                    && !hit.only_here
            })
            .map(|hit| hit.reference)
            .collect();
        self.stage(record.session, settings, record.id, references)
    }

    fn stage(
        &mut self,
        session: Id,
        settings: Id,
        recall: Id,
        references: Vec<Reference>,
    ) -> Vec<Reference> {
        let previous = self
            .0
            .iter()
            .position(|x| x.session == session)
            .and_then(|i| self.0.remove(i));
        if references.is_empty() {
            return vec![];
        }
        let reuse = previous
            .filter(|frame| frame.written && frame.settings == settings && frame.recall != recall)
            .map(|frame| {
                frame
                    .references
                    .into_iter()
                    .filter(|r| references.contains(r))
                    .collect()
            })
            .unwrap_or_default();
        self.0.push_front(Frame {
            session,
            settings,
            recall,
            written: false,
            references,
        });
        self.0.truncate(MAX_SESSIONS);
        reuse
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preference() -> Reference {
        Reference {
            id: Id::new_v4(),
            revision: Id::new_v4(),
            form: Representation::Knowledge,
        }
    }

    #[test]
    fn only_confirmed_unchanged_references_survive_the_next_submission() {
        let mut window = HookContext::default();
        let (session, settings) = (Id::new_v4(), Id::new_v4());
        let (first, second, third) = (Id::new_v4(), Id::new_v4(), Id::new_v4());
        let (a, b) = (preference(), preference());
        let corrected = Reference {
            revision: Id::new_v4(),
            ..b
        };
        assert!(
            window
                .stage(session, settings, first, vec![a, b])
                .is_empty()
        );
        // A timeout or closed pipe must leave the next turn self-contained.
        assert!(
            window
                .stage(session, settings, second, vec![a, b])
                .is_empty()
        );
        window.written(session, second);
        assert_eq!(
            window.stage(session, settings, third, vec![a, corrected]),
            vec![a]
        );
        window.written(session, third);
        assert!(window.stage(session, settings, third, vec![a]).is_empty());
        window.written(session, third);
        assert!(
            window
                .stage(session, Id::new_v4(), first, vec![a])
                .is_empty()
        );
    }

    #[test]
    fn reset_and_eviction_cannot_be_undone_by_late_receipts() {
        let mut window = HookContext::default();
        let (session, settings, first) = (Id::new_v4(), Id::new_v4(), Id::new_v4());
        let a = preference();
        window.stage(session, settings, first, vec![a]);
        window.reset(session);
        window.written(session, first);
        assert!(window.0.is_empty());
        window.stage(session, settings, first, vec![a]);
        window.written(session, first);
        for _ in 0..MAX_SESSIONS {
            assert!(
                window
                    .stage(Id::new_v4(), settings, Id::new_v4(), vec![a])
                    .is_empty()
            );
        }
        assert_eq!(window.0.len(), MAX_SESSIONS);
        assert!(
            window
                .stage(session, settings, Id::new_v4(), vec![a])
                .is_empty()
        );
    }
}
