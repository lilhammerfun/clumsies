//! Reconstruct familiarity from surviving observations. One episode can
//! mention an object many times and support several relations at once.
use crate::{
    Id, Timestamp,
    retention::{Retention, Significance},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MemoryState {
    pub first_observed_at: Option<Timestamp>,
    pub last_observed_at: Option<Timestamp>,
    pub last_recalled_at: Option<Timestamp>,
    pub observations: usize,
    pub strength: f64,
    pub half_life_days: f64,
    pub salience: Option<f64>,
}

#[derive(Default)]
pub struct Observations {
    first: Option<Timestamp>,
    last: Option<Timestamp>,
    episodes: BTreeMap<Id, (Timestamp, Significance)>,
}

impl Observations {
    pub fn add(&mut self, experience: Id, at: Timestamp, signal: Significance) {
        self.first = Some(self.first.map_or(at, |old| old.min(at)));
        self.last = Some(self.last.map_or(at, |old| old.max(at)));
        let entry = self.episodes.entry(experience).or_insert((at, signal));
        entry.0 = entry.0.min(at);
        if signal.score() > entry.1.score() {
            entry.1 = signal;
        }
    }

    pub fn retention(&self) -> Option<Retention> {
        let mut episodes = self.episodes.values().copied().collect::<Vec<_>>();
        episodes.sort_by_key(|(at, _)| *at);
        let mut ordered = episodes.into_iter();
        let (first, signal) = ordered.next()?;
        let mut retention = Retention::new(first, signal);
        for (at, mut signal) in ordered {
            signal.independent_repetition = Some(100);
            retention.reinforce(at, signal);
        }
        Some(retention)
    }

    pub fn state(
        &self,
        retention: Retention,
        now: Timestamp,
        last_recalled_at: Option<Timestamp>,
    ) -> MemoryState {
        MemoryState {
            first_observed_at: self.first,
            last_observed_at: self.last,
            last_recalled_at,
            observations: self.episodes.len(),
            strength: retention.remaining(now),
            half_life_days: retention.half_life_days,
            salience: self
                .episodes
                .values()
                .filter_map(|(_, s)| s.score())
                .reduce(f64::max),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_episode_cannot_strengthen_itself_and_recall_is_not_observation() {
        let mut history = Observations::default();
        let source = Id::new_v4();
        history.add(source, 20, Significance::default());
        history.add(source, 10, Significance::default());
        let retention = history.retention().unwrap();
        assert_eq!(retention, Retention::new(10, Significance::default()));
        let state = history.state(retention, 40, Some(30));
        assert_eq!(state.observations, 1);
        assert_eq!(state.first_observed_at, Some(10));
        assert_eq!(state.last_observed_at, Some(20));
        assert_eq!(state.salience, None);
        assert_eq!(state.strength, history.state(retention, 40, None).strength);
        history.add(
            Id::new_v4(),
            26,
            Significance {
                surprise: Some(90),
                ..Default::default()
            },
        );
        assert!(history.retention().unwrap().half_life_days > retention.half_life_days);
    }
}
