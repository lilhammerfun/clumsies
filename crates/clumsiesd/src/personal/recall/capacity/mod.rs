//! A failed prompt is not a capacity probe. The target and cue are known,
//! the source is readable, and the full budget is measured independently
//! from ordinary early-stopping retrieval.
mod measure;
mod sweep;
#[cfg(test)]
mod tests;

use super::{
    Index, Result, Store,
    store::{self, Connection, Fields, Statements, key},
};
use crate::personal::{Error, changes, now};
use clumsies_bridge::library::Assessment;
use clumsies_memory::{
    Id, RuleError, Timestamp,
    recall::{Reference, Representation},
    retention::{Capacity, CapacitySample, Decision, Form, ProbeResult},
    stable_id, text,
};
use hawdb::Value;
use std::collections::BTreeSet;

const DAY: i64 = 86_400_000;

fn sample(
    device: Id,
    reference: Reference,
    budget_ms: u32,
    at: Timestamp,
    cue: Id,
    result: ProbeResult,
) -> CapacitySample {
    let form = match reference.form {
        Representation::Original => Form::Original,
        Representation::Episode => Form::Summary,
        Representation::Knowledge => Form::Understanding,
    };
    // Repeated attempts on the same UTC day cannot create independent misses.
    // A success always survives a later miss.
    let key = match result {
        ProbeResult::Found => "hit",
        ProbeResult::Unreachable => "miss",
        ProbeResult::Inconclusive => "incomplete",
    };
    let probe = stable_id(
        "capacity",
        &[
            &device.to_string(),
            &reference.id.to_string(),
            &reference.revision.to_string(),
            &budget_ms.to_string(),
            &(at / DAY).to_string(),
            key,
        ],
    );
    CapacitySample {
        version: reference.revision,
        device,
        probe,
        cue,
        budget_ms,
        form,
        at,
        result,
    }
}

fn record(tx: &mut Connection, id: Id, value: &CapacitySample) -> Result<()> {
    tx.exec(
        "INSERT INTO capacity(probe,object_id,measured_at,sample) VALUES($1,$2,$3,$4)
        ON CONFLICT(probe) DO UPDATE SET measured_at=excluded.measured_at,sample=excluded.sample",
        &[
            key(value.probe),
            key(id),
            Value::Int(value.at),
            Value::Binary(serde_json::to_vec(value)?),
        ],
    )
}

/// Normal retrieval can prove a form usable but cannot prove the opposite.
pub(super) fn found(
    tx: &mut Connection,
    device: Id,
    reference: Reference,
    budget: u32,
    at: Timestamp,
) -> Result<()> {
    record(
        tx,
        reference.id,
        &sample(device, reference, budget, at, Id::nil(), ProbeResult::Found),
    )
}

/// A review may protect an accessible item but must never create a reason
/// to discard it. Only a background check can authorize a release.
enum Probe {
    Review(Option<String>),
    Maintenance,
}

impl Store {
    pub async fn assess(
        &self,
        index: &Index,
        id: Id,
        version: Id,
        cue: Option<String>,
    ) -> Result<Assessment> {
        self.probe(index, id, version, Probe::Review(cue)).await
    }

    async fn probe(&self, index: &Index, id: Id, version: Id, reason: Probe) -> Result<Assessment> {
        let cue = match &reason {
            Probe::Review(cue) => cue.as_deref(),
            Probe::Maintenance => None,
        };
        if cue.is_some_and(|v| v.trim().is_empty() || v.len() > 1024) {
            return Err(RuleError::Invalid("capacity cue").into());
        }
        let status = index.status().await?;
        let device = self.device;
        self.write(move |tx| {
            let prefs = store::settings(tx)?.values;
            let at = now();
            let doc = changes::revision(tx, id, version)?;
            let target = measure::Target::resolve(tx, doc, at)?;
            let maintenance = matches!(reason, Probe::Maintenance);
            let authorized = prefs.observe && prefs.auto_release && prefs.sync && prefs.recall;
            if maintenance && (!authorized || !single_device_confirmed(tx, at)?) {
                return Err(Error::Denied);
            }
            let requested = match &reason {
                Probe::Review(Some(cue)) => cue.as_str(),
                _ => &target.cue,
            };
            let budget_ms = prefs.budget_ms.max_ms();
            let ready = status.ready
                && (!prefs.local_models || status.models_ready)
                && tx.one("SELECT id FROM index_queue LIMIT 1", &[])?.is_none();
            let result = if ready && budget_ms > 0 && prefs.recall {
                target.measure(tx, requested, budget_ms)?
            } else {
                ProbeResult::Inconclusive
            };
            let cue = stable_id("capacity-cue", &[&text::normalized(requested)]);
            let value = sample(device, target.reference, budget_ms, at, cue, result);
            if maintenance || (prefs.observe && result == ProbeResult::Found) {
                record(tx, target.reference.id, &value)?;
            }
            decide(tx, &target, &value, maintenance)
        })
        .await
    }
}

fn decide(
    tx: &mut Connection,
    target: &measure::Target,
    value: &CapacitySample,
    allowed: bool,
) -> Result<Assessment> {
    let reference = target.reference;
    // Include this measurement in the preview without counting today's
    // persisted copy twice. Reviewing a miss does not save that miss.
    let mut samples = vec![value.clone()];
    let mut report = Assessment {
        id: reference.id,
        version: reference.revision,
        form: value.form,
        budget_ms: value.budget_ms,
        decision: Decision::InsufficientEvidence,
        success: 0,
        misses: 0,
        inconclusive: 0,
        released: false,
    };
    for row in tx.rows(
        "SELECT sample FROM capacity WHERE object_id=$1 AND measured_at>=$2",
        &[key(reference.id), Value::Int(value.at - 30 * DAY)],
    )? {
        let entry: CapacitySample = serde_json::from_slice(row.bytes("sample")?)?;
        if entry.version != reference.revision
            || entry.budget_ms != value.budget_ms
            || entry.form != value.form
        {
            continue;
        }
        if entry.probe != value.probe {
            samples.push(entry);
        }
    }
    for entry in &samples {
        match entry.result {
            ProbeResult::Found => report.success += 1,
            ProbeResult::Unreachable => report.misses += 1,
            ProbeResult::Inconclusive => report.inconclusive += 1,
        }
    }
    let confirmed = single_device_confirmed(tx, value.at)?;
    let devices = BTreeSet::from([value.device]);
    let capacity = Capacity {
        devices: &devices,
        version: value.version,
        budget_ms: value.budget_ms,
        protected: target.protected,
        form: value.form,
    };
    report.decision = capacity.decide(&samples);
    if report.decision == Decision::Release {
        if !confirmed || value.result != ProbeResult::Unreachable || !target.can_release(tx)? {
            report.decision = Decision::InsufficientEvidence;
        } else if allowed {
            target.release(tx, value.at)?;
            report.released = true;
        }
    }
    Ok(report)
}

fn single_device_confirmed(tx: &mut Connection, at: Timestamp) -> Result<bool> {
    let row = tx
        .one(
            "SELECT devices,last_sync,sync_error FROM library WHERE singleton=1",
            &[],
        )?
        .ok_or(Error::Integrity)?;
    // Absence of evidence from a second device never establishes global
    // unreachability. We do not copy private retrieval traces to the cloud.
    Ok(row.int("devices")? == 1
        && row.optional_text("sync_error")?.is_none()
        && row
            .optional_int("last_sync")?
            .is_some_and(|last| (0..300_000).contains(&(at - last))))
}
