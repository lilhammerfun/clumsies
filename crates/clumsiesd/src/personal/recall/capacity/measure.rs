//! Measure the fastest valid path from a specific cue. Include checksum
//! verification and decoding, but exclude lock contention and model startup.
use super::super::verify;
use super::{
    Connection, DAY, Error, Fields, Id, ProbeResult, Reference, Representation, Result, RuleError,
    Statements, Timestamp, changes, key, store, text,
};
use clumsies_memory::{
    experience::{Coverage, episode_id, original_id},
    knowledge::Validity,
    record::{Document, Fact},
};
use std::time::{Duration, Instant};

pub(super) struct Target {
    pub reference: Reference,
    pub cue: String,
    pub protected: bool,
    basis: String,
    parent: Option<Id>,
    observation: Option<Id>,
}

impl Target {
    pub fn resolve(tx: &mut Connection, doc: Document, at: Timestamp) -> Result<Self> {
        let data = match doc.fact {
            Fact::Experience(_) => store::get(tx, episode_id(doc.id))?,
            Fact::Observation(_) => store::get(tx, original_id(doc.id))?,
            _ => doc,
        };
        let mut parent = data.fact.parent();
        let mut observation = None;
        let mut protected = false;
        let (form, primary, secondary) = match &data.fact {
            Fact::Knowledge(k) => {
                let current = k.current();
                protected = k.protected()
                    || current.validity != Validity::Active
                    || !current.meaning.exceptions.is_empty();
                (
                    Representation::Knowledge,
                    current.meaning.statement.clone(),
                    current.meaning.guidance.clone(),
                )
            }
            Fact::Original(o) => {
                let e = store::get(tx, episode_id(o.experience))?;
                let Fact::Episode(episode) = e.fact else {
                    return Err(Error::Integrity);
                };
                observation = Some(o.observation);
                (
                    Representation::Original,
                    episode.goal,
                    text::short(&o.text, 256),
                )
            }
            Fact::Episode(e) => {
                parent = Some(e.experience);
                protected = e.retention.protected;
                (
                    Representation::Episode,
                    e.goal.clone(),
                    e.action
                        .clone()
                        .or_else(|| e.outcome.clone())
                        .unwrap_or_default(),
                )
            }
            _ => return Err(RuleError::InvalidTarget.into()),
        };
        if let Some(owner) = parent {
            let Fact::Experience(experience) = store::get(tx, owner)?.fact else {
                return Err(Error::Integrity);
            };
            protected |= experience.protected;
            for id in store::incoming(tx, owner, &["in_experience"])? {
                if let Some(Document {
                    fact: Fact::Knowledge(k),
                    ..
                }) = store::fetch(tx, id)?
                {
                    protected |= k.protected() || !k.current().meaning.exceptions.is_empty();
                }
            }
        }
        let basis = format!("{primary} {secondary}");
        let cue = if (at / DAY) % 2 == 0 || secondary.is_empty() {
            primary
        } else {
            secondary
        };
        Ok(Self {
            reference: Reference {
                id: data.id,
                revision: data.version,
                form,
            },
            cue: text::short(&cue, 160),
            basis,
            parent,
            observation,
            protected,
        })
    }

    pub fn measure(&self, tx: &mut Connection, cue: &str, budget: u32) -> Result<ProbeResult> {
        let tokens = text::terms(cue);
        let common = text::terms(&self.basis).intersection(&tokens).count();
        if common == 0
            || (common < 2 && !text::normalized(&self.basis).contains(&text::normalized(cue)))
        {
            return Ok(ProbeResult::Inconclusive);
        }
        let limit = Duration::from_millis(u64::from(budget));
        let scope = verify::Scope {
            focus: None,
            as_of: None,
            known_at: None,
            goal: cue,
            experience: self.parent,
            history: true,
            quotes: true,
            target: self.observation,
        };
        let read = |tx: &mut Connection| match self.observation {
            Some(event) => verify::quote(tx, &scope, event),
            None => verify::replay(tx, &scope, self.reference),
        };
        let start = Instant::now();
        let Some(hit) = read(tx)? else {
            return Ok(ProbeResult::Inconclusive);
        };
        if hit.reference != self.reference {
            return Ok(ProbeResult::Inconclusive);
        }
        if start.elapsed() <= limit {
            return Ok(ProbeResult::Found);
        }
        // A complete second route must also be measured. A missing keyword
        // match or a broken edge is an inconclusive probe, not a timed miss.
        let start = Instant::now();
        let candidates = store::keywords(tx, cue, 64)?;
        let path = if let Some(parent) = self.parent {
            let summary = episode_id(parent);
            (candidates.contains(&parent) || candidates.contains(&summary))
                && match self.observation {
                    Some(id) => store::outgoing(tx, summary, &["cites"])?.contains(&id),
                    None => store::outgoing(tx, summary, &["summarizes"])?.contains(&parent),
                }
        } else {
            candidates.contains(&self.reference.id)
        };
        if !path || read(tx)?.is_none() {
            return Ok(ProbeResult::Inconclusive);
        }
        Ok(if start.elapsed() <= limit {
            ProbeResult::Found
        } else {
            ProbeResult::Unreachable
        })
    }

    pub fn can_release(&self, tx: &mut Connection) -> Result<bool> {
        if self.protected {
            return Ok(false);
        }
        if let Some(parent) = self.parent {
            if self.observation.is_none() {
                // A summary cannot erase the last path to a retained or
                // temporarily absent original, or a still useful meaning.
                if !store::incoming(tx, parent, &["in_experience", "previous_experience"])?
                    .is_empty()
                {
                    return Ok(false);
                }
                for row in tx.rows(
                    "SELECT id,version,content,digest,compressed FROM records
                     WHERE parent=$1 AND kind='observation' AND deleted=false",
                    &[key(parent)],
                )? {
                    let Fact::Observation(observation) = store::decode(&row)?.fact else {
                        return Err(Error::Integrity);
                    };
                    if !matches!(
                        observation.coverage,
                        Coverage::Discarded | Coverage::NotCollected
                    ) {
                        return Ok(false);
                    }
                }
            } else if !store::outgoing(tx, episode_id(parent), &["summarizes"])?.contains(&parent) {
                return Ok(false);
            }
        }
        // A never-uploaded original need not be shared in order to be
        // released. A changed cloud version is reconciled first.
        let row = tx
            .one(
                "SELECT dirty,base FROM records WHERE id=$1",
                &[key(self.reference.id)],
            )?
            .ok_or(Error::Integrity)?;
        Ok(!row.flag("dirty")?
            || (self.observation.is_some()
                && row.optional_id("base")?.is_none()
                && !store::settings(tx)?.values.sync_originals))
    }

    pub fn release(&self, tx: &mut Connection, at: Timestamp) -> Result<()> {
        if let Some(id) = self.observation {
            let event = store::get(tx, id)?;
            if !changes::release(tx, &event, at)? {
                return Err(RuleError::InvalidTransition.into());
            }
            let parent = store::get(tx, self.parent.ok_or(Error::Integrity)?)?;
            return store::put(tx, &Document::new(parent.id, parent.fact, at));
        }
        let doc = store::get(tx, self.parent.unwrap_or(self.reference.id))?;
        changes::forget(tx, &doc, at)
    }
}
