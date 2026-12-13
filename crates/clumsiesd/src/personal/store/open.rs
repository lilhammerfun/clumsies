//! Acquire one personal library, then initialize or upgrade its schema.
use super::{Error, Fields, Result, Settings, Statements, Store, blocking, decode, key, offers};
use crate::personal::index::codec;
use clumsies_memory::Id;
use hawdb::{Database, HawDBError, Value};
use std::{path::Path, sync::Arc};
use tokio::{
    sync::Mutex,
    time::{Duration, Instant, sleep},
};

impl Store {
    pub async fn open(directory: &Path, owner: Id) -> Result<Self> {
        codec::install()?;
        let path = directory.join("personal.hawdb");
        // HawDB takes the branch lease lazily on first access. A previous
        // process can still be releasing it just after a confirmed stop.
        // Only repeat admission, never a schema change or user transaction.
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut delay = Duration::from_millis(15);
        let (db, empty) = loop {
            let candidate = path.clone();
            match blocking(move || admit(&candidate)).await {
                Err(Error::Storage(reason)) if matches!(*reason, HawDBError::BranchBusy { .. }) => {
                    if Instant::now() + delay > deadline {
                        tracing::warn!("personal library is still busy");
                        return Err(Error::Storage(reason));
                    }
                    tracing::debug!("waiting for the previous library handle to close");
                    sleep(delay).await;
                    delay = (delay * 2).min(Duration::from_millis(200));
                }
                result => break result?,
            }
        };
        blocking(move || initialize(db, empty, owner)).await
    }
}

fn admit(path: &Path) -> Result<(Database, bool)> {
    let mut db = Database::open(path)?;
    let defined = db
        .query_sql("SELECT table_name FROM information_schema.tables WHERE table_name='library'")?;
    Ok((db, defined.rows.is_empty()))
}

fn initialize(mut db: Database, empty: bool, owner: Id) -> Result<Store> {
    if empty {
        let mut tx = db.begin_transaction()?;
        for statement in include_str!("schema.sql")
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            tx.exec(statement, &[])?;
        }
        offers::install(&mut tx)?;
        tx.exec(
            "INSERT INTO library(singleton,schema_version,owner,device,settings,
              generation,pull_cursor,devices,pending_devices) VALUES(1,4,$1,$2,$3,0,0,0,0)",
            &[
                key(owner),
                key(Id::new_v4()),
                Value::Binary(serde_json::to_vec(&Settings::default())?),
            ],
        )?;
        tx.commit()?;
    }
    let mut tx = db.begin_transaction()?;
    let row = tx
        .one(
            "SELECT owner,device,schema_version FROM library WHERE singleton=1",
            &[],
        )?
        .ok_or(Error::Integrity)?;

    if row.id("owner")? != owner {
        return Err(Error::Switched);
    }
    let device = row.id("device")?;
    let version = row.int("schema_version")?;
    match version {
        1 | 2 => {
            if version == 1 {
                offers::install(&mut tx)?;
            }
            // Rebuild the projection without revising any knowledge, resyncing,
            // or loading all past experiences and original messages.
            tx.exec(
                "ALTER TABLE records ADD COLUMN only_here BOOLEAN DEFAULT false",
                &[],
            )?;
            let rows = tx.rows(
                "SELECT id,version,content,digest,compressed FROM records
                 WHERE kind='knowledge' AND deleted=false",
                &[],
            )?;
            for row in rows {
                let doc = decode(&row)?;
                if let clumsies_memory::record::Fact::Knowledge(k) = doc.fact
                    && k.current().meaning.only_here
                {
                    tx.exec(
                        "UPDATE records SET only_here=true WHERE id=$1",
                        &[key(doc.id)],
                    )?;
                }
            }
        }
        3 | 4 => {}
        _ => return Err(Error::Integrity),
    }
    if version < 4 {
        tx.exec("ALTER TABLE library ADD COLUMN analysis_scope TEXT", &[])?;
        tx.exec("UPDATE library SET schema_version=4 WHERE singleton=1", &[])?;
        tx.commit()?;
    } else {
        tx.rollback();
    }
    Ok(Store {
        db: Arc::new(Mutex::new(db)),
        device,
    })
}
