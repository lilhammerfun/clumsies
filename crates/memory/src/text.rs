//! Normalization shared by the local fallback, graph search and scope checks.

use std::collections::BTreeSet;
use unicode_normalization::UnicodeNormalization;

pub fn normalized(text: &str) -> String {
    text.nfkc()
        .flat_map(char::to_lowercase)
        .map(|ch| if ch.is_alphanumeric() { ch } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn short(text: &str, limit: usize) -> String {
    let mut chars = text.trim().chars();
    let mut result: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        result.pop();
        if limit > 0 {
            result.push('…');
        }
    }
    result
}

pub fn contains_any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|p| text.contains(p))
}

/// Include Latin words and overlapping CJK bigrams. This also makes literal
/// Chinese cues usable while the embedding model or the graph is unavailable.
pub fn terms(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut word = String::new();
    let mut previous = None;
    for c in normalized(text).chars().chain([' ']) {
        if c.is_ascii_alphanumeric() {
            word.push(c);
            previous = None;
            continue;
        }
        if word.len() > 1
            && !matches!(
                word.as_str(),
                "to" | "in"
                    | "on"
                    | "an"
                    | "of"
                    | "what"
                    | "are"
                    | "is"
                    | "the"
                    | "do"
                    | "my"
                    | "it"
                    | "please"
                    | "for"
                    | "from"
                    | "and"
                    | "why"
                    | "you"
                    | "this"
                    | "that"
            )
        {
            out.insert(std::mem::take(&mut word));
        }
        word.clear();
        if c == ' ' {
            previous = None;
            continue;
        }
        if let Some(p) = previous {
            let token = String::from_iter([p, c]);
            if !matches!(
                token.as_str(),
                "我们"
                    | "你们"
                    | "我的"
                    | "你的"
                    | "什么"
                    | "怎么"
                    | "为什么"
                    | "这个"
                    | "那个"
                    | "一下"
                    | "可以"
                    | "就是"
                    | "如何"
                    | "时候"
                    | "还是"
                    | "一个"
                    | "现在"
                    | "请问"
                    | "应该"
                    | "下次"
                    | "以后"
            ) {
                out.insert(token);
            }
        }
        previous = Some(c);
    }
    out
}

pub fn relevance(query: &BTreeSet<String>, target: &str) -> f64 {
    let candidates = terms(target);
    if query.is_empty() || candidates.is_empty() {
        return 0.0;
    }
    let count = query.intersection(&candidates).count();
    count as f64 / ((query.len() * candidates.len()) as f64).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chinese_and_mixed_names() {
        let q = terms("Clumsies三端UI，为什么用Ｔａｕｒｉ");
        for word in ["clumsies", "三端", "ui", "tauri"] {
            assert!(q.contains(word));
        }
        assert_eq!(short(" 你好，Clumsies", 3), "你好…");
    }
}
