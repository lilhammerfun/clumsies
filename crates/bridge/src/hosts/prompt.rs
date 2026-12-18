//! Keep a whole item or omit it. Truncating exceptions can change the
//! meaning of a personal instruction.
use clumsies_memory::recall::Hit;
use serde_json::{Value, json};

pub fn item(hit: &Hit) -> Value {
    json!({
        "reference":hit.reference, "via":hit.via, "text":hit.text, "origin":hit.origin, "scope":hit.scope,
        "claim":hit.claim,"period":hit.period,"observed_in":hit.observed_in,
        "conditions":hit.conditions, "only_here":hit.only_here,
        "validity":hit.validity, "exceptions":hit.exceptions, "historical":hit.historical,
        "verbatim":hit.verbatim, "partial":hit.partial, "actor":hit.actor,
    })
}

pub fn fit(hits: &mut Vec<Hit>) -> bool {
    let mut remaining = 5200usize;
    // Allow room for the hook envelope and safety guidance, even for CJK text.
    let mut bytes = 8_000usize;
    let previous = hits.len();
    hits.retain(|hit| {
        let encoded = item(hit).to_string();
        let size = encoded.chars().count() + 1;
        if size <= remaining && encoded.len() < bytes {
            remaining -= size;
            bytes -= encoded.len() + 1;
            return true;
        }
        false
    });
    let kept: Vec<_> = hits.iter().map(|h| h.reference).collect();
    hits.retain(|h| h.via.is_none_or(|r| kept.contains(&r)));
    hits.len() < previous
}

#[cfg(test)]
mod tests {
    use super::*;
    use clumsies_memory::{
        Id,
        recall::{Reference, Representation},
    };

    #[test]
    fn omit_oversized_utf8_item_without_losing_later_conditions_or_exceptions() {
        let short = Hit {
            meaning_version: None,
            via: None,
            reference: Reference {
                id: Id::new_v4(),
                revision: Id::new_v4(),
                form: Representation::Knowledge,
            },
            text: "比较方案时先给表格".into(),
            origin: None,
            validity: None,
            scope: None,
            claim: None,
            observed_in: None,
            period: None,
            conditions: vec![vec!["比较".into(), "选型".into()]],
            exceptions: vec!["不要表格".into()],
            only_here: true,
            historical: false,
            sources: vec![],
            verbatim: false,
            actor: None,
            partial: false,
        };
        let large = Hit {
            text: "例".repeat(3000),
            ..short.clone()
        };
        let mut hits = vec![large, short.clone()];
        assert!(fit(&mut hits));
        assert_eq!(hits, [short]);
        let entry = item(&hits[0]);
        assert_eq!(entry["only_here"], true);
        assert_eq!(entry["conditions"], json!([["比较", "选型"]]));
        assert_eq!(entry["exceptions"], json!(["不要表格"]));
    }
}
