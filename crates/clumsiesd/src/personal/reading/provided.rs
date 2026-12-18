use super::{Error, Result, Store, item, store};
use clumsies_bridge::library::{OfferedContent, Provided};
use clumsies_memory::{Id, experience::Coverage, recall::Representation, record::Fact};
use store::{
    Connection, Fields, Statements, key,
    offers::{JournalEntry, OfferProof},
};

impl Store {
    pub async fn provided(&self, recall: Id) -> Result<Vec<Provided>> {
        self.read(move |conn| {
            let row = conn
                .one("SELECT content FROM recalls WHERE id=$1", &[key(recall)])?
                .ok_or(Error::Missing)?;
            let JournalEntry { record, proofs } = serde_json::from_slice(row.bytes("content")?)?;
            let mut offered = Vec::with_capacity(record.offered.len());
            for reference in record.offered {
                let mut detail = Provided {
                    reference,
                    item: None,
                    content: None,
                    changed: false,
                    adopted: record.used.as_ref().map(|used| used.contains(&reference)),
                };
                if let Some(doc) = store::fetch(conn, reference.id)?.filter(|d| !d.fact.deleted()) {
                    detail.changed = doc.version != reference.revision;
                    let proof = proofs.iter().find(|p| p.reference == reference);
                    match &doc.fact {
                        Fact::Knowledge(k) => {
                            detail.item = Some(item(&doc)?);
                            if let Some(proof) = proof {
                                detail.changed |= proof.meaning_version != Some(k.current().id);
                            }
                        }
                        Fact::Episode(_) | Fact::Original(_) => {
                            if let Some(parent) = doc.fact.parent()
                                && let Some(owner) = store::fetch(conn, parent)?
                                && matches!(owner.fact, Fact::Experience(_))
                            {
                                detail.item = Some(item(&owner)?);
                            }
                        }
                        _ => {}
                    }
                    if let (Some(proof), Some(_)) = (proof, &detail.item) {
                        detail.content = resolve(conn, proof, &doc.fact)?;
                    }
                }
                offered.push(detail);
            }
            Ok(offered)
        })
        .await
    }
}

// The current document version and the time-specific interpretation selected
// from it are different identities. A deleted source or missing revision
// leaves a receipt, never a substitute quotation.
fn resolve(
    conn: &mut Connection,
    proof: &OfferProof,
    fact: &Fact,
) -> Result<Option<OfferedContent>> {
    let mut content = OfferedContent {
        text: String::new(),
        historical: proof.historical,
        partial: proof.partial,
        scope: None,
        application: None,
        only_here: false,
        conditions: vec![],
        exceptions: vec![],
        via: proof.via,
    };
    match (fact, proof.reference.form) {
        (Fact::Knowledge(k), Representation::Knowledge) => {
            let Some(r) = std::iter::once(k.current())
                .chain(k.history())
                .find(|r| Some(r.id) == proof.meaning_version)
            else {
                return Ok(None);
            };
            let meaning = &r.meaning;
            content.text = r.offered_text(proof.historical);
            content.scope = Some(meaning.scope.clone());
            content.application = meaning
                .claim
                .as_ref()
                .map(|claim| claim.application.clone());
            content.only_here = meaning.only_here;
            content.conditions.clone_from(&meaning.conditions);
            content.exceptions.clone_from(&meaning.exceptions);
        }
        (Fact::Episode(e), Representation::Episode) => content.text = e.summary(),
        (Fact::Original(o), Representation::Original) => {
            let Some(event) = store::fetch(conn, o.observation)? else {
                return Ok(None);
            };
            let Fact::Observation(event) = event.fact else {
                return Ok(None);
            };
            if event.experience != o.experience
                || !matches!(event.coverage, Coverage::Full | Coverage::Partial)
            {
                return Ok(None);
            }
            content.text = o.quotation();
        }
        _ => return Ok(None),
    }
    Ok(proof.matches(&content.text).then_some(content))
}
