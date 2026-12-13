use super::{Error, Result, Store, item, store};
use clumsies_bridge::library::Provided;
use clumsies_memory::{
    Id,
    recall::{Record, Representation},
};
use store::{Fields, Statements, key};

impl Store {
    pub async fn provided(&self, recall: Id) -> Result<Vec<Provided>> {
        self.read(move |conn| {
            let row = conn
                .one("SELECT content FROM recalls WHERE id=$1", &[key(recall)])?
                .ok_or(Error::Missing)?;
            let record: Record = serde_json::from_slice(row.bytes("content")?)?;
            let mut offered = Vec::with_capacity(record.offered.len());
            for reference in record.offered {
                let mut detail = Provided {
                    reference,
                    item: None,
                    changed: false,
                    adopted: record.used.as_ref().map(|used| used.contains(&reference)),
                };
                // No need to open an original merely to identify its episode.
                if let Some(row) = conn.one(
                    "SELECT version,parent FROM records WHERE id=$1 AND deleted=false",
                    &[key(reference.id)],
                )? {
                    let target = match reference.form {
                        Representation::Knowledge => reference.id,
                        Representation::Original | Representation::Episode => row.id("parent")?,
                    };
                    detail.changed = row.id("version")? != reference.revision;
                    if let Some(doc) = store::fetch(conn, target)?
                        && !doc.fact.deleted()
                    {
                        detail.item = Some(item(&doc)?);
                    }
                }
                offered.push(detail);
            }
            Ok(offered)
        })
        .await
    }
}
