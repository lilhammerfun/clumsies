//! Predicate names are hints for candidate order. They do not license
//! content. An explicit path ("projects X maintains") additionally constrains
//! the first step, so facts about other roles cannot seed the traversal.
use clumsies_memory::text::contains_any;

pub(super) fn split_path(query: &str) -> Option<(&str, &str)> {
    for marker in ["的项目", "的仓库"] {
        if let Some((before, after)) = query.split_once(marker) {
            return Some((before, after));
        }
    }
    for marker in [
        "projects that",
        "projects by",
        "projects using",
        "projects maintained",
        "projects developed",
    ] {
        if let Some((before, after)) = query.split_once(marker) {
            return Some((
                &query[before.len()..],
                if before.trim().is_empty() {
                    after
                } else {
                    before
                },
            ));
        }
    }
    None
}

pub(super) fn personal(text: &str) -> bool {
    contains_any(
        text,
        &[
            "我开发",
            "我负责",
            "我维护",
            "我创建",
            "我创立",
            "我在做",
            "我使用",
            "本人开发",
            "本人负责",
            "本人维护",
            "i develop",
            "i maintain",
            "by me",
        ],
    )
}

pub(super) fn across(text: &str) -> bool {
    contains_any(
        text,
        &[
            "所有项目",
            "各个项目",
            "各项目",
            "每个项目",
            "哪些项目",
            "all projects",
            "each project",
            "across projects",
            "which projects",
        ],
    )
}

pub(super) fn predicates(text: &str) -> Vec<&'static str> {
    let mut result = Vec::new();
    let database = contains_any(text, &["数据库", "database"]);
    if database {
        result.push("database_is");
    }
    if contains_any(text, &["架构", "技术栈", "stack"])
        || (!database
            && contains_any(
                text,
                &[
                    "技术",
                    "存储",
                    "依赖",
                    "工具",
                    "用什么",
                    "用了什么",
                    "框架",
                    "使用",
                    "采用",
                    "depend",
                    "uses",
                    "using",
                    "use ",
                ],
            ))
    {
        result.extend(["uses", "stopped_using", "depends_on", "database_is"]);
    }
    let mut roles = Vec::new();
    if contains_any(text, &["开发", "develop"]) {
        roles.push("develops");
    }
    if contains_any(text, &["维护", "maintain"]) {
        roles.push("maintains");
    }
    if contains_any(
        text,
        &["创始", "创立", "创建", "founder", "founded", "created"],
    ) {
        roles.extend(["founded", "founded_by", "has_founder"]);
    }
    if contains_any(text, &["负责", "主管", "led by", "leads", "in charge"]) {
        roles.extend(["led_by", "responsible_for"]);
    }
    if roles.is_empty() && contains_any(text, &["谁", "who", "projects by"]) {
        roles.extend([
            "develops",
            "maintains",
            "founded",
            "led_by",
            "responsible_for",
        ]);
    }
    result.extend(roles);
    for (verb, cues) in [
        (
            "decided",
            &["决定", "为什么", "决策", "选型", "decision", "why"][..],
        ),
        (
            "assesses",
            &["看法", "认为", "评价", "反馈", "意见", "opinion", "view"],
        ),
        ("also_known_as", &["别名", "名字", "叫", "alias", "name"]),
        (
            "works_for",
            &["任职", "就职", "工作单位", "works for", "employer"],
        ),
    ] {
        if contains_any(text, cues) {
            result.push(verb);
        }
    }
    result.sort_unstable();
    result.dedup();
    result
}

pub(in crate::personal) fn relation_terms(query: &str) -> std::collections::BTreeSet<String> {
    let mut terms = clumsies_memory::text::terms(query);
    // General verbs are already represented by the predicate. In
    // “使用什么数据库” the verb cannot by itself match a UI framework.
    terms.retain(|word| {
        !matches!(
            word.as_str(),
            "使用" | "采用" | "用了" | "using" | "uses" | "use" | "项目" | "project" | "projects"
        )
    });
    terms
}
