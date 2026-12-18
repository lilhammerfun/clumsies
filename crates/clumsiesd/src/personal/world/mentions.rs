//! Locate literal names only. A generated explanation or a guessed spelling
//! must never be presented as a quotation from the session log.
use super::Catalog;
use aho_corasick::{AhoCorasick, MatchKind};
use clumsies_memory::{
    knowledge::Meaning,
    world::{Entity, Mention, name_key},
};

pub(super) fn token(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '#' | '+')
}

fn span(sentence: &str, entity: &Entity, catalog: Option<&Catalog>) -> Option<(usize, usize)> {
    let labels = catalog
        .into_iter()
        .flat_map(|c| c.by_name.iter())
        .filter(|(_, objects)| objects.iter().any(|e| e.id() == entity.id()))
        .map(|(s, _)| s.as_str());
    let matcher = AhoCorasick::builder()
        .ascii_case_insensitive(true)
        .match_kind(MatchKind::LeftmostLongest)
        .build(std::iter::once(entity.name.as_str()).chain(labels))
        .ok()?;
    let mut found = matcher.find_iter(sentence).filter(|m| {
        let term = &sentence[m.start()..m.end()];
        !(term.starts_with(token) && sentence[..m.start()].ends_with(token)
            || term.ends_with(token) && sentence[m.end()..].starts_with(token))
    });
    let first = found.next()?;
    if found.next().is_some() {
        return None;
    }
    Some((first.start(), first.end()))
}

pub(in crate::personal) fn locate(
    text: &str,
    meaning: &Meaning,
    catalog: Option<&Catalog>,
) -> Vec<Mention> {
    let Some(claim) = &meaning.claim else {
        return vec![];
    };
    if text.len() > 16_384 || claim.is_instruction() {
        return vec![];
    }
    let mut literal = text.match_indices(&meaning.statement);
    let pieces = if let Some((offset, sentence)) = literal.next() {
        if literal.next().is_some() {
            return vec![];
        }
        vec![(offset, sentence)]
    } else {
        let mut offset = 0;
        text.split_inclusive(['。', '！', '？', '\n', ';', '；'])
            .take(32)
            .map(|part| {
                let start = offset;
                offset += part.len();
                (start, part)
            })
            .collect()
    };
    let mut best = vec![];
    let mut tied = false;
    for (offset, part) in pieces {
        let mentions = claim
            .participants
            .iter()
            .enumerate()
            .filter_map(|(participant, p)| {
                let (start, end) = span(part, &p.entity, catalog)?;
                Some(Mention {
                    participant,
                    start: text[..offset + start].chars().count() as u32,
                    end: text[..offset + end].chars().count() as u32,
                })
            })
            .collect::<Vec<_>>();
        if mentions.len() > best.len() {
            best = mentions;
            tied = false;
        } else if mentions.len() == best.len() {
            tied = true;
        }
    }
    if tied { vec![] } else { best }
}

/// Check a literal reference at token boundaries, including punctuation
/// significant in programming language names. C is not a mention of C++.
pub(in crate::personal) fn contains_name(text: &str, name: &str) -> bool {
    let text = name_key(text);
    let label = name_key(name);
    !label.is_empty()
        && text.match_indices(&label).any(|(i, _)| {
            !(label.starts_with(token) && text[..i].ends_with(token)
                || label.ends_with(token) && text[i + label.len()..].starts_with(token))
        })
}
