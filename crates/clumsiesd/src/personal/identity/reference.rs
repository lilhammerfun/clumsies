//! Cross-turn reference resolution is deliberately local. A name can be
//! supplied by the preceding user turn or by an explicit clarification.
//! Neither assistant text nor a conversation's checkout can fill that role.
use crate::personal::{
    Result,
    store::{self, Connection, Fields, Statements, key},
    world::Catalog,
};
use clumsies_memory::{
    Id,
    experience::{Coverage, Observation, original_id},
    formation::Suggestion,
    knowledge::{Evidence, Origin, Relation},
    record::Fact,
    world::{Entity, name_key},
};
use hawdb::Value;
use regex::Regex;
use std::{collections::BTreeMap, sync::LazyLock};

static SPECIFY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:我说的(?:是)?|我指的(?:是)?|这里的|刚才的)\s*([\p{Han}[:alnum:]_.+-]{1,48}?)?\s*(?:指的是|是|指)?\s*(维护|开发|负责)\s*([\p{Han}[:alnum:]_.+-]{1,48}?)\s*的\s*([\p{Han}[:alnum:]_.+-]{1,48})[。！!]?$")
        .expect("explicit identifying relationship")
});
static QUALIFIED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:负责)?(维护|开发|负责)\s*([\p{Han}[:alnum:]_.+-]{1,48}?)\s*的\s*([\p{Han}[:alnum:]_.+-]{1,48}?)\s*(?:也|还)?\s*((?:负责维护|维护|开发|任职于|就职于)[^。；？?!！\n]{1,128})[。！!]?$")
        .expect("subject identified by a previous relation")
});

fn predicate(verb: &str) -> &'static str {
    match verb {
        "维护" => "maintains",
        "负责" => "responsible_for",
        _ => "develops",
    }
}
static PRONOUN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(他|她|它)\s*(?:也|还)?\s*((?:负责维护|维护|开发|任职于|就职于|使用|采用|依赖|的数据库是|的许可证是)[^。；？?!！\n]{1,128})[。！!]?$")
        .expect("singular subject in a declarative sentence")
});

pub(in crate::personal) struct Linked {
    pub text: String,
    pub source: Observation,
    pub basis: Evidence,
    pub suggestions: Vec<Suggestion>,
}

fn preceding(tx: &mut Connection, event: &Observation) -> Result<Option<Observation>> {
    let Some(row) = tx.one(
        "SELECT id,version,content,digest,compressed FROM records WHERE session_key=$1
         AND id<>$2 AND kind='observation' AND actor='user' AND deleted=false
         AND occurred<=$3 ORDER BY occurred DESC,seq DESC LIMIT 1",
        &[
            key(event.source.session_id()),
            key(event.source.id()),
            Value::Int(event.occurred_at.unwrap_or(event.seen_at)),
        ],
    )?
    else {
        return Ok(None);
    };
    let Fact::Observation(prior) = store::decode(&row)?.fact else {
        return Ok(None);
    };
    if prior.coverage != Coverage::Full || prior.observed_in != event.observed_in {
        return Ok(None);
    }
    Ok(Some(prior))
}

fn subjects(tx: &mut Connection, observation: Id, person: bool) -> Result<Vec<Entity>> {
    let rows = tx.rows(
        "SELECT source_id FROM memory_events WHERE event_id=$1 AND source_id<>$1 LIMIT 17",
        &[key(observation)],
    )?;
    if rows.len() > 16 {
        return Ok(vec![]);
    }
    let mut found = BTreeMap::new();
    for row in rows {
        let Fact::Knowledge(k) = store::get(tx, row.id("source_id")?)?.fact else {
            continue;
        };
        let revision = k.current();
        if revision.origin != Origin::Explicit
            || revision.validity != clumsies_memory::knowledge::Validity::Active
        {
            continue;
        }
        let Some(claim) = &revision.meaning.claim else {
            continue;
        };
        if claim.is_instruction() {
            continue;
        }
        for p in &claim.participants {
            if matches!(p.role.as_str(), "object" | "subject")
                && p.entity.kind == if person { "person" } else { "project" }
                && p.entity.name != "本人"
            {
                found.insert(p.entity.id(), p.entity.clone());
            }
        }
    }
    Ok(found.into_values().collect())
}

pub(in crate::personal) fn resolve_reference(
    tx: &mut Connection,
    event: &Observation,
    text: &str,
    catalog: &Catalog,
) -> Result<Option<Linked>> {
    let text = text.trim();
    let (source, basis, suggestions, resolved, original_text) = if let Some(c) =
        SPECIFY.captures(text)
    {
        let Some(prior) = preceding(tx, event)?.filter(|o| o.ambiguous) else {
            return Ok(None);
        };
        let Some(peer) = catalog.unique(&c[3]) else {
            return Ok(None);
        };
        let name = match (c.get(1), &c[4]) {
            (Some(name), "那位" | "那个人" | "那一个") => name.as_str(),
            (None, name) => name,
            _ => return Ok(None),
        };
        let Some(person) = super::unique_neighbour(tx, peer.id(), name, predicate(&c[2]))? else {
            return Ok(None);
        };
        let Some(raw) = store::fetch(tx, original_id(prior.source.id()))? else {
            return Ok(None);
        };
        let Fact::Original(original) = raw.fact else {
            return Ok(None);
        };
        if original.observation != prior.source.id() || original.experience != prior.experience {
            return Ok(None);
        }
        let place = prior.observed_in.as_ref();
        let mut context = Catalog::for_source(tx, &original.text, place, prior.source.id())?;
        if !context.has_collision(&original.text)
            || !context.understand(&original.text, place).is_empty()
            || !context.distinguish(name, person.id)
        {
            return Ok(None);
        }
        let candidates = context.understand(&original.text, place);
        (prior, event.clone(), candidates, person.id, original.text)
    } else if let Some(c) = QUALIFIED.captures(text) {
        let Some(peer) = catalog.unique(&c[2]) else {
            return Ok(None);
        };
        let name = &c[3];
        let Some(person) = super::unique_neighbour(tx, peer.id(), name, predicate(&c[1]))? else {
            return Ok(None);
        };
        let Some(source) = person.source else {
            return Ok(None);
        };
        let Some(doc) = store::fetch(tx, source)? else {
            return Ok(None);
        };
        let Fact::Observation(prior) = doc.fact else {
            return Ok(None);
        };
        if prior.occurred_at.unwrap_or(prior.seen_at) > event.occurred_at.unwrap_or(event.seen_at) {
            return Ok(None);
        }
        let place = event.observed_in.as_ref();
        let phrase = format!("{name} {}", &c[4]);
        let mut context = Catalog::for_source(tx, &phrase, place, event.source.id())?;
        if !context.distinguish(name, person.id) {
            return Ok(None);
        }
        (
            event.clone(),
            prior,
            context.understand(&phrase, place),
            person.id,
            text.to_owned(),
        )
    } else if let Some(c) = PRONOUN.captures(text) {
        let Some(prior) = preceding(tx, event)? else {
            return Ok(None);
        };
        let people = &c[1] != "它";
        let objects = subjects(tx, prior.source.id(), people)?;
        let [one] = objects.as_slice() else {
            return Ok(None);
        };
        let phrase = format!("{} {}", one.name, &c[2]);
        let place = event.observed_in.as_ref();
        let mut context = Catalog::for_source(tx, &phrase, place, event.source.id())?;
        if !context.distinguish(&name_key(&one.name), one.id()) {
            return Ok(None);
        }
        (
            event.clone(),
            prior,
            context.understand(&phrase, place),
            one.id(),
            text.to_owned(),
        )
    } else {
        return Ok(None);
    };
    let [statement] = suggestions.as_slice() else {
        return Ok(None);
    };
    if !statement.meaning.claim.as_ref().is_some_and(|claim| {
        !claim.is_instruction() && claim.participants.iter().any(|p| p.entity.id() == resolved)
    }) {
        return Ok(None);
    }
    Ok(Some(Linked {
        text: original_text,
        source,
        suggestions,
        basis: Evidence {
            mentions: vec![],
            experience: basis.experience,
            observation: basis.source.id(),
            relation: Relation::Qualifies,
            recorded_at: Some(event.seen_at),
            qualification: Some("用于确认这句话指的是谁或什么对象".into()),
        },
    }))
}
