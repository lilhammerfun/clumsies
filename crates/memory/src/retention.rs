//! Forgetting changes accessibility, never the validity of an instruction.
//! Capacity evidence is tied to a specific representation and version.
use crate::{Id, RuleError, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const DAY_MS: f64 = 86_400_000.0;

/// A signal the system did not observe is different from a measured zero.
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Significance {
    pub emotion: Option<u8>,
    pub surprise: Option<u8>,
    pub consequence: Option<u8>,
    pub explicit_feedback: Option<u8>,
    pub independent_repetition: Option<u8>,
}
impl Significance {
    pub fn score(&self) -> Option<f64> {
        let mut sum = 0.0;
        let mut weight = 0.0;
        for (s, w) in [
            (self.emotion, 0.15),
            (self.surprise, 0.2),
            (self.consequence, 0.25),
            (self.explicit_feedback, 0.15),
            (self.independent_repetition, 0.25),
        ] {
            if let Some(v) = s {
                sum += f64::from(v.min(100)) * w;
                weight += w;
            }
        }
        (weight > 0.0).then(|| sum / (weight * 100.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Retention {
    pub strength: f64,
    pub half_life_days: f64,
    pub reinforced_at: Timestamp,
    pub protected: bool,
}

impl Retention {
    pub fn new(at: Timestamp, signal: Significance) -> Self {
        let salience = signal.score().unwrap_or(0.25);
        Self {
            strength: 0.35 + salience * 0.65,
            half_life_days: 2.0 + salience * 12.0,
            reinforced_at: at,
            protected: false,
        }
    }
    pub fn verify(&self) -> Result<(), RuleError> {
        if !(0.0..=1.0).contains(&self.strength) || !(0.01..=3650.0).contains(&self.half_life_days)
        {
            return Err(RuleError::Invalid("retention strength or half-life"));
        }
        Ok(())
    }
    pub fn remaining(&self, at: Timestamp) -> f64 {
        let age = at.saturating_sub(self.reinforced_at).max(0) as f64 / DAY_MS;
        self.strength * 2_f64.powf(-age / self.half_life_days)
    }
    /// Called only after independent evidence has been established.
    pub fn reinforce(&mut self, at: Timestamp, signal: Significance) {
        let age = at.saturating_sub(self.reinforced_at).max(0) as f64 / DAY_MS;
        let spacing = if age <= 7.0 { 1.0 } else { 0.5 };
        let v = signal.score().unwrap_or(0.5);
        self.strength = (self.remaining(at) + 0.25 + v * 0.4).min(1.0);
        self.half_life_days = (self.half_life_days * (1.0 + spacing * (0.5 + v))).min(3650.);
        self.reinforced_at = at.max(self.reinforced_at);
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    Original,
    Summary,
    Understanding,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProbeResult {
    Found,
    Unreachable,
    /// Failures of the device, index, network or model, early exits, and
    /// unidentified targets must not be counted as capacity failures.
    Inconclusive,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CapacitySample {
    pub version: Id,
    pub device: Id,
    pub probe: Id,
    pub cue: Id,
    pub budget_ms: u32,
    pub form: Form,
    pub at: Timestamp,
    pub result: ProbeResult,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Protected,
    Keep,
    InsufficientEvidence,
    Release,
}

pub struct Capacity<'a> {
    pub version: Id,
    pub form: Form,
    pub budget_ms: u32,
    pub protected: bool,
    pub devices: &'a BTreeSet<Id>,
}
impl Capacity<'_> {
    /// Evidence is invalidated by a version/budget change. A normal success
    /// for any path or device in the assessment period protects the content.
    pub fn decide(&self, samples: &[CapacitySample]) -> Decision {
        if self.protected {
            return Decision::Protected;
        }
        if self.devices.is_empty() || self.budget_ms == 0 {
            return Decision::InsufficientEvidence;
        }
        for device in self.devices {
            let mut probes = BTreeSet::new();
            let mut cues = BTreeSet::new();
            for s in samples.iter().filter(|s| {
                s.version == self.version
                    && s.device == *device
                    && s.form == self.form
                    && s.budget_ms == self.budget_ms
            }) {
                match s.result {
                    ProbeResult::Found => return Decision::Keep,
                    ProbeResult::Unreachable => {
                        probes.insert(s.probe);
                        cues.insert(s.cue);
                    }
                    ProbeResult::Inconclusive => {}
                }
            }
            if probes.len() < 3 || cues.len() < 2 {
                return Decision::InsufficientEvidence;
            }
        }
        Decision::Release
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decay_and_reinforcement_use_independent_evidence() {
        let mut m = Retention::new(0, Significance::default());
        let at = (m.half_life_days * DAY_MS) as i64;
        assert!((m.remaining(at) - 0.5 * m.strength).abs() < 1e-8);
        let old = m;
        m.reinforce(
            at,
            Significance {
                emotion: Some(92),
                ..Default::default()
            },
        );
        assert!(m.half_life_days > old.half_life_days);
        assert_eq!(Significance::default().score(), None);
    }
    #[test]
    fn retries_and_single_device_failures_do_not_erase() {
        let d = Id::new_v4();
        let mut ds = BTreeSet::from([d]);
        let version = Id::new_v4();
        let mut samples = vec![
            CapacitySample {
                device: d,
                version,
                form: Form::Original,
                probe: Id::new_v4(),
                cue: Id::new_v4(),
                budget_ms: 200,
                at: 10,
                result: ProbeResult::Unreachable
            };
            3
        ];
        let assess = |devices: &BTreeSet<Id>, s: &[CapacitySample]| {
            Capacity {
                version,
                form: Form::Original,
                budget_ms: 200,
                devices,
                protected: false,
            }
            .decide(s)
        };
        assert_eq!(assess(&ds, &samples), Decision::InsufficientEvidence);
        for s in samples.iter_mut() {
            s.probe = Id::new_v4();
            s.cue = Id::new_v4()
        }
        assert_eq!(assess(&ds, &samples), Decision::Release);
        ds.insert(Id::new_v4());
        assert_eq!(assess(&ds, &samples), Decision::InsufficientEvidence);
        ds = BTreeSet::from([d]);
        samples[0].result = ProbeResult::Found;
        assert_eq!(assess(&ds, &samples), Decision::Keep);
    }
}
