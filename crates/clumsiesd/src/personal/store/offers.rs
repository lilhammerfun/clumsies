//! Local reverse lookup for the exact versions offered on this device.
//! The journal is authoritative. The projection stores no prompt or answer.
use super::{Connection, Fields, Result, Statements, key, optional};
use clumsies_memory::recall::Record;
use hawdb::Value;

pub(super) fn install(tx: &mut Connection) -> Result<()> {
    tx.exec(
        "CREATE TABLE offers (
        object_id TEXT NOT NULL, recall_id TEXT NOT NULL, experience TEXT,
        recorded_at BIGINT NOT NULL, PRIMARY KEY (object_id, recall_id)
    )",
        &[],
    )?;
    tx.exec(
        "CREATE INDEX offered_at ON offers(object_id,recorded_at)",
        &[],
    )?;
    tx.exec("CREATE INDEX offered_in ON offers(experience)", &[])?;
    let mut offset = 0;
    loop {
        let rows = tx.rows(
            "SELECT content FROM recalls ORDER BY recorded_at,id LIMIT 64 OFFSET $1",
            &[Value::Int(offset)],
        )?;
        for row in &rows {
            let record = serde_json::from_slice(row.bytes("content")?)?;
            project(tx, &record)?;
        }
        if rows.len() < 64 {
            return Ok(());
        }
        offset += 64;
    }
}

pub(in crate::personal) fn project(tx: &mut Connection, record: &Record) -> Result<()> {
    for reference in &record.offered {
        tx.exec(
            "INSERT INTO offers(object_id, recall_id, experience, recorded_at) VALUES($1,$2,$3,$4)",
            &[
                key(reference.id),
                key(record.id),
                optional(record.experience),
                Value::Int(record.at),
            ],
        )?;
    }
    Ok(())
}
