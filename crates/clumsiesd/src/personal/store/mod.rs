//! One persistent HawDB directory per authenticated person and service.
//! The same commit publishes relational facts, graph edges, CJK full text,
//! new versions, and work for the vector projection and cloud.
pub(super) mod attention;
mod connection;
pub(super) mod entities;
mod extraction;
mod graph;
pub(super) mod offers;
mod open;
mod records;
pub(super) mod timeline;

use super::{Error, Result};
use clumsies_bridge::settings::{Preferences, Settings, SyncStatus};
use clumsies_memory::{Id, RuleError};
use hawdb::{Database, Value};
use std::sync::Arc;
use tokio::sync::Mutex;

pub(super) use connection::{Connection, Fields, Statements, key, optional, string};
pub(super) use extraction::History;
pub(super) use graph::{incoming, outgoing};
pub(super) use records::{decode, fetch, get, keywords, put, write_remote};

#[derive(Clone)]
pub(super) struct Store {
    db: Arc<Mutex<Database>>,
    pub reviews: Arc<super::analysis::Reviews>,
    pub device: Id,
}

impl Store {
    /// The owned lock is acquired asynchronously before scheduling blocking
    /// work. No model or network I/O can run inside a database operation.
    pub async fn access<T, F>(&self, run: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Database) -> Result<T> + Send + 'static,
    {
        let mut db = self.db.clone().lock_owned().await;
        blocking(move || run(&mut db)).await
    }
    pub async fn write<T, F>(&self, run: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection<'_>) -> Result<T> + Send + 'static,
    {
        self.access(move |db| {
            let mut tx = db.begin_transaction()?;
            match run(&mut tx) {
                Ok(result) => {
                    tx.commit()?;
                    Ok(result)
                }
                Err(e) => {
                    tx.rollback();
                    Err(e)
                }
            }
        })
        .await
    }
    pub async fn read<T, F>(&self, run: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection<'_>) -> Result<T> + Send + 'static,
    {
        self.access(move |db| {
            let mut tx = db.begin_transaction()?;
            let result = run(&mut tx);
            tx.rollback();
            result
        })
        .await
    }
    pub async fn settings(&self) -> Result<Settings> {
        self.read(settings).await
    }
    /// Run before attaching the profile or starting background work. An
    /// authorization granted to one destination must never follow a change
    /// of provider, route or extraction model.
    pub async fn bind_analysis(&self, scope: Option<Id>) -> Result<()> {
        self.write(move |conn| {
            let previous = conn
                .one("SELECT analysis_scope FROM library WHERE singleton=1", &[])?
                .ok_or(Error::Integrity)?
                .optional_id("analysis_scope")?;
            let mut prefs = settings(conn)?;
            if previous != scope || (prefs.values.external_analysis && scope.is_none()) {
                prefs.values.external_analysis = false;
                save_settings(conn, prefs)?;
                conn.exec(
                    "UPDATE library SET analysis_scope=$1 WHERE singleton=1",
                    &[optional(scope)],
                )?;
            }
            Ok(())
        })
        .await
    }

    pub async fn configure(&self, expected: Id, mut values: Preferences) -> Result<Settings> {
        if !values.observe || !values.keep_originals {
            values.external_analysis = false;
        }
        values.validate()?;
        self.write(move |conn| {
            let mut previous = settings(conn)?;
            if previous.version != expected {
                return Err(RuleError::StaleRevision.into());
            }
            if values.budget_ms != previous.values.budget_ms {
                conn.exec("DELETE FROM capacity WHERE measured_at>=0", &[])?;
            }
            if !values.observe || !values.keep_originals {
                if let Some(grant) = &mut previous.extraction {
                    grant.enabled = false;
                }
                clear_analysis(conn)?;
            } else {
                let removed = previous
                    .values
                    .hosts
                    .iter()
                    .filter(|host| !values.allows(host))
                    .map(String::as_str)
                    .collect::<Vec<_>>();
                if !removed.is_empty() {
                    extraction::cancel_hosts(conn, &removed)?;
                }
            }
            if values.sync_originals && !previous.values.sync_originals {
                conn.exec("UPDATE library SET pull_cursor=0 WHERE singleton=1", &[])?;
            }
            previous.values = values;
            save_settings(conn, previous)
        })
        .await
    }
    pub async fn sync_status(&self, originals: bool, in_progress: bool) -> Result<SyncStatus> {
        self.read(move |conn| {
            let row = conn.one(
                "SELECT last_sync,sync_error,devices,pending_devices FROM library WHERE singleton=1",
                &[],
            )?.ok_or(Error::Integrity)?;
            let query = if originals {
                "SELECT count(*) AS n FROM records WHERE dirty=true"
            } else {
                "SELECT count(*) AS n FROM records WHERE dirty=true AND (kind<>'original' OR deleted=true)"
            };
            let pending = conn.count(query, &[])?;
            let deletions = conn.count(
                "SELECT count(*) AS n FROM records WHERE dirty=true AND deleted=true", &[],
            )?;
            Ok(SyncStatus {
                last_success: row.optional_int("last_sync")?,
                last_error: row.optional_text("sync_error")?.map(str::to_owned),
                pending,
                deletions,
                devices: row.int("devices")? as u32,
                pending_devices: row.int("pending_devices")? as u32,
                in_progress,
            })
        }).await
    }
}

async fn blocking<T: Send + 'static>(
    run: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(run)
        .await
        .map_err(|_| Error::Integrity)?
}

fn clear_analysis(conn: &mut Connection) -> Result<()> {
    conn.exec("DELETE FROM analysis_queue WHERE attempts>=-1", &[])?;
    Ok(())
}

fn save_settings(conn: &mut Connection, mut updated: Settings) -> Result<Settings> {
    updated.version = Id::new_v4();
    conn.exec(
        "UPDATE library SET settings=$1,generation=generation+1 WHERE singleton=1",
        &[Value::Binary(serde_json::to_vec(&updated)?)],
    )?;
    Ok(updated)
}

pub(super) fn settings(conn: &mut Connection) -> Result<Settings> {
    let row = conn
        .one("SELECT settings FROM library WHERE singleton=1", &[])?
        .ok_or(Error::Integrity)?;
    Ok(serde_json::from_slice(row.bytes("settings")?)?)
}
