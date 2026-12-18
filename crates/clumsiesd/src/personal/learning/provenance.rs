//! Both the host API and the extraction worker propose claims. The owner
//! library decides whether the cited message actually supports each endpoint.
use super::*;
use clumsies_memory::{
    experience::{Coverage, original_id},
    world::name_key,
};

pub(super) fn check(
    tx: &mut Connection,
    meaning: &mut Meaning,
    sources: &[Observation],
) -> Result<()> {
    let Some(claim) = meaning.claim.as_deref().filter(|c| !c.is_instruction()) else {
        return Ok(());
    };
    if claim.predicate == "also_known_as" {
        return Err(Error::Denied);
    }
    let names = claim
        .participants
        .iter()
        .map(|p| p.entity.name.as_str())
        .collect::<Vec<_>>();
    let mut expected = None;
    for o in sources {
        let event = o.source.id();
        let Some(Document {
            fact: Fact::Original(original),
            ..
        }) = store::fetch(tx, original_id(event))?
        else {
            return Err(Error::Denied);
        };
        if o.actor != Actor::User
            || o.coverage != Coverage::Full
            || original.observation != event
            || original.experience != o.experience
        {
            return Err(Error::Denied);
        }
        let sentence = world::assertion(&original.text, &names).ok_or(Error::Denied)?;
        if claim
            .attribute
            .as_ref()
            .is_some_and(|a| !world::supports_attribute(sentence, a))
        {
            return Err(Error::Denied);
        }
        let qualifier = world::environment(sentence).map(str::to_owned);
        if expected
            .as_ref()
            .is_some_and(|previous| *previous != qualifier)
        {
            return Err(Error::Denied);
        }
        expected = Some(qualifier);

        // A generated edge cannot reverse or relabel an explicit declaration.
        let catalog = Catalog::for_source(tx, sentence, o.observed_in.as_ref(), event)?;
        for explicit in catalog.understand(sentence, o.observed_in.as_ref()) {
            let Some(local) = explicit
                .meaning
                .claim
                .as_deref()
                .filter(|c| !c.is_instruction())
            else {
                continue;
            };
            if local.participants.len() != claim.participants.len()
                || !local.participants.iter().all(|p| {
                    names
                        .iter()
                        .any(|n| name_key(n) == name_key(&p.entity.name))
                })
            {
                continue;
            }
            if local.predicate != claim.predicate
                || local.attribute != claim.attribute
                || local.participants.iter().any(|p| {
                    !claim.participants.iter().any(|q| {
                        p.role == q.role && name_key(&p.entity.name) == name_key(&q.entity.name)
                    })
                })
            {
                return Err(Error::Denied);
            }
        }
    }
    if let Some(Some(condition)) = expected {
        let group = vec![condition];
        if !meaning.conditions.contains(&group) {
            meaning.conditions.push(group);
        }
    }
    Ok(())
}
