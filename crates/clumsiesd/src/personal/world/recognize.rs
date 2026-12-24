//! High precision cues for the offline path. Aliases and unrecognized
//! relation types are open-ended; these patterns only detect explicit forms.
use clumsies_memory::{
    text::contains_any,
    world::{ProjectScope, name_key},
};
use regex::Regex;
use std::sync::LazyLock;

const CURRENT: &[&str] = &[
    "这个项目",
    "当前项目",
    "本项目",
    "该项目",
    "这个仓库",
    "当前仓库",
    "本仓库",
    "this project",
    "this repository",
    "this repo",
    "current project",
];
const ALL: &[&str] = &[
    "所有项目",
    "任何项目",
    "任意项目",
    "每个项目",
    "跨所有项目",
    "不分项目",
    "无论哪个项目",
    "all projects",
    "every project",
    "across projects",
];

pub(super) fn here(text: &str) -> Option<&'static str> {
    let lower = text.to_lowercase();
    CURRENT.iter().copied().find(|c| lower.contains(c))
}
pub(super) fn universal(text: &str) -> bool {
    let text = text.to_lowercase();
    ALL.iter().any(|cue| {
        let Some((before, after)) = text.split_once(cue) else {
            return false;
        };
        let before = before.trim_end();
        let after = after.trim_start();
        // “比较所有项目的方案” describes the objects being compared.
        // A universal qualifier must govern the instruction itself.
        before.is_empty()
            || [
                "在",
                "对",
                "适用于",
                "针对",
                "用于",
                "不论",
                "无论",
                "in",
                "on",
                "for",
                "across",
            ]
            .iter()
            .any(|p| before.ends_with(p))
            || ["不分项目", "无论哪个项目", "跨所有项目", "across projects"].contains(cue)
            || (["以后", "今后", "请记住", "记住"]
                .iter()
                .any(|p| before.ends_with(p))
                && ["都", "一律", "统一", "里", "中"]
                    .iter()
                    .any(|p| after.starts_with(p)))
    }) && !contains_any(
        &text,
        &[
            "不是所有项目",
            "并非所有项目",
            "not all projects",
            "除了",
            "除外",
            "except ",
        ],
    )
}

static SUFFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)(?:^|[,，。；;：:\s、和与])(?:请记住|记住|我希望|我想|请|帮我|以后|今后|每次|只|仅|在|对|针对|关于|给|看一下|看看|查询|比较|对比|用于|说|比较一下|撤销要求|取消之前的要求|for |in )*?([[:alnum:]\p{Han}_+.#-]{1,48}?)\s*(?:这个)?项目"
).expect("project suffix")
});
static PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(?:^|[\s，,：:])(?:项目[：:\s]+|project\s+)[「“"]?([\p{Han}[:alnum:]_+.#-]{1,48})"#,
    )
    .expect("project prefix")
});
static NAMED_ACTIVITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"^(?:以后|今后|请记住|记住|每次)(?:在|给|针对|对)?\s*([a-zA-Z0-9_.-]+|[\p{Han}]{2,10}?)(?:里|中)?(?:比较方案|对比方案|选型时)"
).expect("named activity")
});

fn plausible(name: &str) -> bool {
    !matches!(
        name.to_ascii_lowercase().as_str(),
        "uses"
            | "uses."
            | "is"
            | "has"
            | "for"
            | "in"
            | "by"
            | "that"
            | "and"
            | "or"
            | "with"
            | "to"
    ) && !matches!(
        name,
        "这" | "那"
            | "本"
            | "该"
            | "当前"
            | "这个"
            | "那个"
            | "每个"
            | "任何"
            | "任意"
            | "所有"
            | "多个"
            | "一个"
            | "不同"
            | "新"
            | "其他"
            | "哪个"
            | "全部"
            | "所有的"
            | "我们"
            | "我的"
            | "我"
            | "两个"
            | "三个"
            | "各个"
            | "各"
            | "别的"
            | "讨论"
            | "技术"
            | "喜欢"
            | "不喜欢"
            | "需要"
            | "先"
            | "在"
            | "这个项目"
            | "不分"
    ) && !name.ends_with('的')
        && !contains_any(
            name,
            &[
                "项目",
                "不是",
                "哪些",
                "什么",
                "几个",
                "哪个",
                "多少",
                "如何",
                "怎么",
                "是否",
                "那些",
                "所有",
                "每个",
                "有什么",
                "曾经",
            ],
        )
}
fn trim_prefix(mut value: &str) -> &str {
    for _ in 0..5 {
        if let Some(prefix) = [
            "以后",
            "今后",
            "每次",
            "请记住",
            "我希望",
            "只在",
            "仅在",
            "针对",
            "关于",
            "看看",
            "看一下",
            "介绍一下",
            "介绍",
            "了解",
            "查询",
            "总结",
            "概述",
            "列出",
            "讲讲",
            "帮忙",
            "写",
            "请比较",
            "请问",
            "帮我",
            "对比",
            "比较",
            "请",
            "在",
            "给",
            "对",
            "说",
            "沿用",
            "提到",
            "参考",
            "拿",
            "用",
            "以",
            "为",
        ]
        .into_iter()
        .find(|p| value.starts_with(p))
        {
            value = &value[prefix.len()..];
        } else {
            break;
        }
    }
    value
}

pub(super) fn named_projects(text: &str) -> Vec<String> {
    let mut values = Vec::new();
    for re in [&*SUFFIX, &*PREFIX, &*NAMED_ACTIVITY] {
        for capture in re.captures_iter(text).take(12) {
            let mut name = trim_prefix(capture[1].trim().trim_end_matches("这个"));
            // A subject in “某人是某项目的…” is not part of the project name.
            if capture[0].ends_with("项目")
                && text[capture.get(0).unwrap().end()..]
                    .trim_start()
                    .starts_with('的')
                && let Some((person, project)) = name.rsplit_once('是')
                && !person.is_empty()
                && !project.is_empty()
            {
                name = project;
            }
            for verb in ["开发了", "开发", "维护", "负责", "加入"] {
                if let Some((_, object)) = name.rsplit_once(verb) {
                    name = object;
                    break;
                }
            }
            let parts: Vec<_> = name.split(['和', '与', '、']).collect();
            let parts = if parts.iter().any(|s| s.chars().count() < 2) {
                vec![name]
            } else {
                parts
            };
            for value in parts {
                if !value.is_empty() && plausible(value) && !values.iter().any(|s| s == value) {
                    values.push(value.to_owned());
                }
            }
        }
    }
    values
}

/// A comparison may borrow facts from an example. It does not inherit
/// that project's instructions. Restrict the cue to the same clause.
pub(super) fn illustration(text: &str, name: &str) -> bool {
    let text = name_key(text);
    let label = name_key(name);
    let boundary = [',', '。', '!', '?', ';', '.'];
    text.match_indices(&label).any(|(pos, _)| {
        let left = text[..pos]
            .rsplit(boundary)
            .next()
            .unwrap_or_default()
            .trim_end();
        let right = text[pos + label.len()..]
            .split(boundary)
            .next()
            .unwrap_or_default()
            .trim();
        ["比如", "例如", "举例", "for example", "such as"]
            .iter()
            .any(|s| left.ends_with(s))
            || [
                "为例",
                "作例子",
                "作为例子",
                "举例",
                "作示例",
                "作为示例",
                "as an example",
                "as the example",
                "as a reference",
            ]
            .iter()
            .any(|s| right.contains(s))
    })
}

pub(super) fn qualifies(text: &str, name: &str) -> bool {
    let value = name_key(text);
    let Some((left, right)) = value.split_once(name) else {
        return false;
    };
    let left = left.trim_end();
    if [
        "提到", "参考", "沿用", "拿", "用", "以", "比如", "例如", "举例", "链接", "查看",
    ]
    .iter()
    .any(|s| left.ends_with(s))
        || ["为例", "项目为例", "作例子", "项目作例子"]
            .iter()
            .any(|s| right.trim_start().starts_with(s))
    {
        return false;
    }
    left.is_empty()
        || [
            "在", "对", "给", "以后", "今后", "针对", "关于", "for", "in", "为", "项目:", "项目 ",
            "project",
        ]
        .iter()
        .any(|s| left.ends_with(s))
        || ["和", "与", "、"].iter().any(|s| left.ends_with(s))
            && right.trim_start().starts_with("项目")
        || [
            "这个项目",
            "项目里",
            "项目中",
            "项目内",
            "仓库里",
            "比较",
            "选型",
            "里",
            "中",
        ]
        .iter()
        .any(|s| right.trim_start().starts_with(s))
}

/// Remove only a resolved project qualifier before matching the activity.
/// The untouched source is still retained by the observation.
pub(super) fn directive(text: &str, application: &ProjectScope, labels: &[&str]) -> String {
    let mut value = text.to_string();
    let mut cues = match application {
        ProjectScope::AllProjects => ALL.to_vec(),
        ProjectScope::Projects { .. } | ProjectScope::Unresolved { .. } => CURRENT.to_vec(),
        _ => return value,
    };
    if let ProjectScope::Projects { projects } = application {
        cues.extend(projects.iter().map(|p| p.name.as_str()));
        cues.extend(labels);
    }
    if let ProjectScope::Projects { projects } = application
        && projects.len() > 1
    {
        // Strip one coordinated qualifier as a unit. Removing the names
        // individually can leave a conjunction inside the activity.
        let mut spans = projects
            .iter()
            .filter_map(|p| value.find(&p.name).map(|i| (i, i + p.name.len())))
            .collect::<Vec<_>>();
        spans.sort_unstable();
        if spans.len() == projects.len()
            && spans.windows(2).all(|pair| {
                value.get(pair[0].1..pair[1].0).is_some_and(|s| {
                    matches!(
                        s.trim().trim_start_matches("项目").trim(),
                        "和" | "与" | "、"
                    )
                })
            })
        {
            let (start, first_end) = spans[0];
            let (_, end) = spans[spans.len() - 1];
            let label = value[start..first_end].to_owned();
            value.replace_range(first_end..end, "");
            return directive(
                &value,
                &ProjectScope::Projects {
                    projects: vec![clumsies_memory::world::Entity::project(&label)],
                },
                &[],
            );
        }
    }
    let mut sorted = cues;
    sorted.sort_by_key(|v| std::cmp::Reverse(v.len()));
    for cue in sorted {
        let lower = value.to_lowercase();
        let Some(index) = lower.find(&cue.to_lowercase()) else {
            continue;
        };
        let Some(end) = value.get(index..).and_then(|v| v.get(cue.len()..)) else {
            continue;
        };
        let Some(start) = value.get(..index) else {
            continue;
        };
        let start = start.trim_end();
        let start = [
            "针对", "只在", "仅在", "在", "给", "对", "for", "in", "For", "In", "across", "Across",
        ]
        .into_iter()
        .find_map(|p| start.strip_suffix(p))
        .unwrap_or(start)
        .trim_end();
        let end = end.trim_start();
        let end = end.strip_prefix("这个项目").unwrap_or(end);
        let end = end
            .strip_prefix("项目")
            .unwrap_or(end)
            .trim_start_matches(['里', '中', '内', '，', ',', '：', ':', ' ']);
        value = if start.ends_with(|c: char| c.is_ascii_alphabetic())
            && end.starts_with(|c: char| c.is_ascii_alphabetic())
        {
            format!("{start} {end}")
        } else {
            format!("{start}{end}")
        };
        break;
    }
    value
}
