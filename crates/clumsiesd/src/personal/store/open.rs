//! Acquire one personal library, then initialize or upgrade its schema.
use super::{
    Connection, Error, Fields, Result, Settings, Statements, Store, blocking, decode, key, offers,
};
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
    // The Windows profile is provisioned by the OS. Flush through it, including
    // every Clumsies directory, without requiring write access to C:\Users.
    // For custom roots outside the profile retain HawDB's default policy.
    #[cfg(windows)]
    let mut db = {
        let directory = path
            .parent()
            .expect("library database has a parent")
            .canonicalize()?;
        let anchor = std::env::home_dir()
            .and_then(|home| home.canonicalize().ok())
            .filter(|home| directory.starts_with(home));
        Database::open_with_config(
            path,
            hawdb::DatabaseConfig {
                namespace_durability_anchor: anchor,
                ..Default::default()
            },
        )?
    };
    #[cfg(not(windows))]
    let mut db = Database::open(path)?;
    let defined = db
        .query_sql("SELECT table_name FROM information_schema.tables WHERE table_name='library'")?;
    Ok((db, defined.rows.is_empty()))
}

// Keep the v4 base schema common to clean installs and upgrades. Every
// install exercises the same sequence of local projection migrations.
fn install_base(db: &mut Database, owner: Id) -> Result<()> {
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
    Ok(())
}

fn initialize(mut db: Database, empty: bool, owner: Id) -> Result<Store> {
    if empty {
        install_base(&mut db, owner)?;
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
        3..=8 => {}
        _ => return Err(Error::Integrity),
    }
    if version < 4 {
        tx.exec("ALTER TABLE library ADD COLUMN analysis_scope TEXT", &[])?;
    }
    if version < 5 {
        // All pre-v5 records lacked typed entities. Do not manufacture a
        // project from the current machine or rewrite synchronized versions.
        super::entities::install(&mut tx)?;
    }
    if version < 6 {
        super::timeline::install(&mut tx)?;
    }
    if version < 7 {
        install_scope(&mut tx)?;
        // Only v5 and later had structured claims. Both projections share
        // one bounded scan. Never rewrite source bytes or mark data dirty.
        if version >= 5 {
            backfill(&mut tx, version)?;
        }
    }
    if version < 8 {
        super::attention::install(&mut tx)?;
        tx.exec("UPDATE library SET schema_version=8 WHERE singleton=1", &[])?;
        tx.commit()?;
    } else {
        tx.rollback();
    }
    Ok(Store {
        db: Arc::new(Mutex::new(db)),
        reviews: Arc::default(),
        device,
    })
}

// Some v5/v6 previews already installed these columns when creating an
// empty library. An older personal library at the same version may lack them.
fn install_scope(tx: &mut Connection) -> Result<()> {
    let columns = tx.rows(
        "SELECT column_name FROM information_schema.columns WHERE table_name='records'",
        &[],
    )?;
    let names = columns
        .iter()
        .map(|row| row.text("column_name"))
        .collect::<Result<Vec<_>>>()?;
    if !names.contains(&"descriptive") {
        tx.exec(
            "ALTER TABLE records ADD COLUMN descriptive BOOLEAN DEFAULT false",
            &[],
        )?;
    }
    if !names.contains(&"application") {
        tx.exec(
            "ALTER TABLE records ADD COLUMN application TEXT DEFAULT 'unbound'",
            &[],
        )?;
    }
    if tx.one(
        "SELECT indexname FROM pg_indexes WHERE tablename='records' AND indexname='by_application'",
        &[],
    )?.is_none() {
        tx.exec("CREATE INDEX by_application ON records(application,descriptive,status,changed)", &[])?;
    }
    Ok(())
}

fn backfill(tx: &mut Connection, version: i64) -> Result<()> {
    let mut after = 0;
    loop {
        let rows = tx.rows(
            "SELECT seq,id,version,content,digest,compressed FROM records
        WHERE seq>$1 AND kind='knowledge' AND deleted=false ORDER BY seq LIMIT 64",
            &[Value::Int(after)],
        )?;
        if rows.is_empty() {
            break;
        }
        for row in rows {
            after = row.int("seq")?;
            let doc = decode(&row)?;
            if version == 5 {
                super::timeline::replace(tx, &doc)?;
            }
            super::records::project_scope(tx, &doc)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
