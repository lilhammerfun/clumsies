//! A page is read and acknowledged in separate database transactions.
//! A network timeout leaves dirty facts and the last committed cursor intact.
use super::{Operation, Service, checked, merge};
use crate::personal::{
    Error, Result, http, now,
    store::{self, Connection, Fields, Statements, Store, string},
};
use clumsies_memory::{
    Id,
    sync::{Delta, Exchange, MAX_BATCH_BYTES, Mutation, PAGE_SIZE},
};
use hawdb::Value;

const MAX_PAGES_PER_PASS: usize = 64;

impl Service {
    /// Caller serializes passes for this device. A false return means that
    /// work remains; the background loop can yield to host requests.
    pub async fn synchronize(&self, db: &Store, token: &str) -> Result<bool> {
        let result = self.run(db, token).await;
        if let Err(e) = &result {
            let code = e.problem().code;
            db.write(move |tx| {
                tx.exec(
                    "UPDATE library SET sync_error=$1 WHERE singleton=1",
                    &[string(&code)],
                )
            })
            .await?;
        }
        result
    }

    async fn run(&self, db: &Store, token: &str) -> Result<bool> {
        let device = db.device;
        for _ in 0..MAX_PAGES_PER_PASS {
            let page = db.read(move |tx| outbound(tx, device)).await?;
            let response = self
                .client
                .post(format!("{}/v1/sync", self.address()))
                .bearer_auth(token)
                .json(&page)
                .send()
                .await
                .map_err(|_| Error::Offline)?;
            let delta: Delta = http::bounded(
                checked(response, Operation::Sync).await?,
                MAX_BATCH_BYTES * 3,
            )
            .await?;
            let complete = db.write(move |tx| acknowledge(tx, &page, &delta)).await?;
            if complete {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

fn acknowledge(tx: &mut Connection, page: &Exchange, delta: &Delta) -> Result<bool> {
    let preferences = store::settings(tx)?.values;
    if !preferences.sync {
        return Ok(true);
    }
    if preferences.sync_originals != page.include_originals {
        return Ok(false);
    }
    if cursor(tx)? != page.cursor
        || delta.cursor < page.cursor
        || (delta.more && delta.cursor == page.cursor)
    {
        return Err(Error::Integrity);
    }

    // Finish only after all uploads and acknowledgement of the last durable pull.
    let done = page.changes.is_empty() && page.cursor == delta.cursor && !delta.more;
    merge::apply(tx, page, delta)?;
    tx.exec(
        "UPDATE library SET pull_cursor=$1, devices=$2, pending_devices=$3, sync_error=NULL
         WHERE singleton=1",
        &[
            Value::Int(delta.cursor),
            Value::Int(i64::from(delta.devices)),
            Value::Int(i64::from(delta.pending_devices)),
        ],
    )?;
    if done {
        tx.exec(
            "UPDATE library SET last_sync=$1 WHERE singleton=1",
            &[Value::Int(now())],
        )?;
    }
    Ok(done)
}

fn cursor(tx: &mut Connection) -> Result<i64> {
    tx.one("SELECT pull_cursor FROM library WHERE singleton=1", &[])?
        .ok_or(Error::Integrity)?
        .int("pull_cursor")
}

fn outbound(tx: &mut Connection, device: Id) -> Result<Exchange> {
    let settings = store::settings(tx)?;
    if !settings.values.sync {
        return Err(Error::Denied);
    }
    let include_originals = settings.values.sync_originals;
    let mut page = Exchange {
        device,
        cursor: cursor(tx)?,
        include_originals,
        changes: Vec::new(),
    };
    let filter = if include_originals {
        ""
    } else {
        "AND (kind<>'original' OR deleted=true)"
    };
    let sql = format!(
        "SELECT id,version,base,content,digest,compressed FROM records WHERE dirty=true {filter}
        ORDER BY deleted DESC,seq LIMIT {PAGE_SIZE}"
    );
    let mut room = MAX_BATCH_BYTES - 1024;
    for row in tx.rows(&sql, &[])? {
        let change = Mutation {
            base: row.optional_id("base")?,
            document: store::decode(&row)?,
        };
        let len = serde_json::to_vec(&change)?.len() + 1;
        if len > room {
            break;
        }
        room -= len;
        page.changes.push(change);
    }
    page.validate()?;
    Ok(page)
}
