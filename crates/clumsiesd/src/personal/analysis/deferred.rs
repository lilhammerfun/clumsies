//! A slow decision may change future salience. It cannot hold up a hook,
//! move an event to a different episode, or reopen a completed retrieval.
use super::{
    Services,
    feedback::{self, Context},
};
use crate::personal::{
    Error, Result, now,
    observation::{self, Judgment, SourceAccess},
    store::{self, Connection, Statements, Store, key},
};
use clumsies_memory::{
    Id,
    experience::{Actor, Coverage, Observation, original_id},
    feedback::{Assessment, Emotion, Response},
    record::{Document, Fact},
};
use hawdb::Value;
use std::{sync::Arc, time::Duration};
use tokio::sync::{Mutex, mpsc};

/// Each open library owns a short best-effort queue. No original text or
/// bearer survives in the queue or crosses a sign-out.
pub(in crate::personal) struct Reviews {
    sender: mpsc::Sender<Pending>,
    receiver: Mutex<mpsc::Receiver<Pending>>,
}

impl Default for Reviews {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel(16);
        Self {
            sender,
            receiver: Mutex::new(receiver),
        }
    }
}

impl Reviews {
    pub fn enqueue(&self, job: Pending) {
        if self.sender.try_send(job).is_err() {
            tracing::debug!("feedback queue full, kept local assessment");
        }
    }

    pub async fn next(&self) -> Option<Pending> {
        self.receiver.lock().await.recv().await
    }
}

#[derive(Clone, Copy)]
pub(in crate::personal) struct Pending {
    event: Id,
    version: Id,
    action: Id,
    action_version: Id,
    settings: Id,
    access: SourceAccess,
}

#[derive(PartialEq, Eq)]
struct Snapshot {
    event: Observation,
    reply: String,
    source: Context,
}

impl Pending {
    pub fn new(event: &Document, action: &Document, settings: Id, access: SourceAccess) -> Self {
        Self {
            event: event.id,
            version: event.version,
            action: action.id,
            action_version: action.version,
            settings,
            access,
        }
    }

    fn read(self, tx: &mut Connection) -> Result<Option<Snapshot>> {
        let settings = store::settings(tx)?;
        if self.settings != settings.version
            || !settings.values.observe
            || !settings.values.keep_originals
            || !settings.values.external_analysis
            || tx
                .one(
                    "SELECT event_id FROM analysis_queue WHERE event_id=$1 AND version=$2",
                    &[key(self.event), key(self.version)],
                )?
                .is_none()
        {
            return Ok(None);
        }
        let Some(doc) = store::fetch(tx, self.event)?.filter(|v| v.version == self.version) else {
            return Ok(None);
        };
        let Fact::Observation(event) = doc.fact else {
            return Ok(None);
        };
        if event.actor != Actor::User
            || event.coverage != Coverage::Full
            || (self.access == SourceAccess::Host && !settings.values.allows(&event.source.host))
        {
            return Ok(None);
        }
        let Some(Document {
            fact: Fact::Original(reply),
            ..
        }) = store::fetch(tx, original_id(self.event))?
        else {
            return Ok(None);
        };
        if reply.observation != self.event || reply.experience != event.experience {
            return Ok(None);
        }
        let Some(action) =
            store::fetch(tx, self.action)?.filter(|v| v.version == self.action_version)
        else {
            return Ok(None);
        };
        let Some(source) = feedback::action_context(
            tx,
            self.settings,
            action,
            &event.source.host,
            event.occurred_at.unwrap_or(event.seen_at),
        )?
        else {
            return Ok(None);
        };
        Ok(Some(Snapshot {
            event,
            reply: reply.text,
            source,
        }))
    }

    fn apply(
        self,
        tx: &mut Connection,
        snapshot: &Snapshot,
        mut decision: Judgment,
    ) -> Result<bool> {
        if self.read(tx)?.as_ref() != Some(snapshot) {
            return Ok(false);
        }
        // A late model classification must not turn an arithmetic or
        // execution error into a correction of stored knowledge.
        decision.feedback.retain(|f| {
            !matches!(
                f.assessment,
                Assessment::Correction | Assessment::ExecutionError | Assessment::Stop
            ) && (f.assessment != Assessment::Unknown || f.emotion != Emotion::Unknown)
        });
        let mut event = snapshot.event.clone();
        if observation::apply_feedback(&mut event.feedback, &decision) {
            event.surprise = decision.surprise;
            event.consequence = decision.consequence;
        }
        if event == snapshot.event {
            return Ok(false);
        }
        event.late_rejection =
            snapshot.event.response() == Response::Normal && event.response() == Response::Expand;
        let priority = event.significance().score().unwrap_or_default();
        let at = now();
        let updated = Document::new(self.event, Fact::Observation(event), at);
        store::put(tx, &updated)?;
        // Keep completion and retry state. A concurrent extractor will
        // discard its stale snapshot and pick the new version up in turn.
        tx.exec(
            "UPDATE analysis_queue SET version=$2,priority=$3 WHERE event_id=$1",
            &[
                key(self.event),
                key(updated.version),
                Value::Float(priority),
            ],
        )?;
        store::attention::refresh(tx, self.event, snapshot.event.experience, priority, at)?;
        Ok(true)
    }
}

impl Services {
    pub async fn review(&self, db: &Store, job: Pending) -> Result<bool> {
        let Some(endpoint) = self.judge.as_ref().filter(|_| self.background_judge()) else {
            return Ok(false);
        };
        let Some(snapshot) = db.read(move |tx| job.read(tx)).await?.map(Arc::new) else {
            return Ok(false);
        };
        let exchange = snapshot.source.exchange(&snapshot.reply);
        let judge = endpoint.judge_while(&exchange, || {
            let snapshot = snapshot.clone();
            db.read(move |tx| Ok(job.read(tx)?.as_ref() == Some(snapshot.as_ref())))
        });
        let decision = tokio::time::timeout(Duration::from_secs(60), judge)
            .await
            .map_err(|_| Error::Offline)??;
        db.write(move |tx| job.apply(tx, &snapshot, decision)).await
    }
}
