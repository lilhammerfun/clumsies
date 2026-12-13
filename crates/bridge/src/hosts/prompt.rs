//! Keep a whole item or omit it. Truncating exceptions can change the
//! meaning of a personal instruction.
use clumsies_memory::recall::Hit;
use serde_json::{Value, json};

pub fn item(hit: &Hit) -> Value {
    json!({
        "reference":hit.reference, "text":hit.text, "origin":hit.origin, "scope":hit.scope,
        "validity":hit.validity, "exceptions":hit.exceptions, "historical":hit.historical,
        "verbatim":hit.verbatim, "partial":hit.partial, "actor":hit.actor,
    })
}

pub fn fit(hits: &mut Vec<Hit>) -> bool {
    let mut remaining = 5200usize;
    let previous = hits.len();
    hits.retain(|hit| {
        let size = item(hit).to_string().chars().count() + 1;
        if size <= remaining {
            remaining -= size;
            return true;
        }
        false
    });
    hits.len() < previous
}
