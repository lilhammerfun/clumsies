//! Conservative offline extraction from first-person utterances. Inference
//! can propose a preference but is not a source of user authority.
use crate::{
    knowledge::{Meaning, Origin},
    text::{contains_any as has, normalized, short},
};

#[derive(Debug, Clone)]
pub struct Suggestion {
    pub meaning: Meaning,
    pub origin: Origin,
}

const TABLE_FIRST: &str = "比较方案时先给出对比表";
const TABLE: &str = "比较方案时用表格展示差异";
const NO_TABLE: &str = "比较方案时不用表格";

/// Canonical rules with the same conditions and mutually exclusive outcomes.
/// An arbitrary sentence containing a shared word is never a replacement.
pub fn incompatible(meaning: &Meaning) -> Vec<crate::Id> {
    if meaning.only_here || !meaning.exceptions.is_empty() && meaning.scope != "比较方案" {
        return Vec::new();
    }
    if meaning.scope != "比较方案" {
        return opposite_preference(meaning).into_iter().collect();
    }
    let opposite: &[&str] = match meaning.statement.as_str() {
        TABLE_FIRST | TABLE => &[NO_TABLE],
        NO_TABLE => &[TABLE, TABLE_FIRST],
        _ => return Vec::new(),
    };
    opposite
        .iter()
        .map(|statement| {
            let mut other = meaning.clone();
            other.statement = (*statement).to_owned();
            // The two polarities have different override phrases. Only match
            // the canonical counterpart, never a user's custom exception set.
            if other.claim.is_some() {
                let target = if *statement == NO_TABLE {
                    "以后比较方案不用表格"
                } else {
                    "以后比较方案先给我表格"
                };
                if let Some(rule) = extract(target) {
                    other.exceptions = rule.meaning.exceptions;
                }
            }
            other.key()
        })
        .collect()
}

/// Reverse only a single, leading polarity. Identical objects and scope
/// matter: liking A is compatible with disliking B, or liking A on weekends.
fn opposite_preference(meaning: &Meaning) -> Option<crate::Id> {
    let text = meaning.statement.to_lowercase();
    if text.contains(['，', ',', '、', '；', ';', '：', ':'])
        || has(
            &text,
            &[
                "但", "如果", "除非", "或者", " unless ", " except ", " or ", " but ",
            ],
        )
    {
        return None;
    }
    for (positive, negative) in [
        ("我喜欢", "我不喜欢"),
        ("我习惯", "我不习惯"),
        ("always ", "never "),
        ("i like ", "i don't like "),
    ] {
        for (prefix, opposite) in [(positive, negative), (negative, positive)] {
            if let Some(subject) = text.strip_prefix(prefix)
                && !subject.trim().is_empty()
                && !subject.trim_start().starts_with('不')
                && !subject.trim_start().starts_with("not ")
            {
                let mut other = meaning.clone();
                other.statement = format!("{opposite}{subject}");
                return Some(other.key());
            }
        }
    }
    None
}

/// Only recognized alternatives compete. Compatible instructions may
/// specify an additional detail, such as presenting a table first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub slot: crate::Id,
    pub answer: crate::Id,
    pub detail: u8,
}

pub fn choice(meaning: &Meaning) -> Option<Choice> {
    let mut canonical = meaning.clone();
    let claim = canonical.claim.as_mut()?;
    if !claim.is_instruction() {
        let mut objects = claim.participants.iter().filter(|p| p.role == "object");
        let object = objects.next()?.entity.id();
        if objects.next().is_some() {
            return None;
        }
        let answer = match claim.predicate.as_str() {
            "database_is" | "led_by" => {
                claim.participants.retain(|p| p.role != "object");
                canonical.statement.clear();
                object
            }
            "uses" | "stopped_using" => {
                let answer = crate::stable_id("usage", &[&claim.predicate]);
                claim.predicate = "uses".into();
                claim.participants.retain(|p| p.role != "purpose");
                answer
            }
            _ => return None,
        };
        return Some(Choice {
            slot: canonical.key(),
            answer,
            detail: 0,
        });
    }
    claim.application = crate::world::ProjectScope::AllProjects;
    canonical.only_here = false;
    if matches!(canonical.statement.as_str(), TABLE_FIRST | TABLE | NO_TABLE) {
        let table = canonical.statement != NO_TABLE;
        let detail = u8::from(canonical.statement == TABLE_FIRST);
        let expected = if table {
            "以后比较方案先给我表格"
        } else {
            "以后比较方案不用表格"
        };
        if canonical.exceptions != extract(expected)?.meaning.exceptions {
            return None;
        }
        canonical.statement = TABLE_FIRST.into();
        canonical.exceptions = extract("以后比较方案先给我表格")?.meaning.exceptions;
        return Some(Choice {
            slot: canonical.key(),
            answer: crate::stable_id("presentation", &[if table { TABLE } else { NO_TABLE }]),
            detail,
        });
    }
    let answer = canonical.key();
    let other = opposite_preference(&canonical)?;
    Some(Choice {
        slot: other.min(answer),
        answer,
        detail: 0,
    })
}

/// The words used in a cancellation can differ from a canonical title.
/// Matching is still subject to a single unambiguous current target.
pub fn names_requirement(cue: &str, meaning: &Meaning) -> bool {
    let statement = normalized(&meaning.statement);
    if statement == cue || normalized(&meaning.title) == cue {
        return true;
    }
    if meaning.scope == "比较方案"
        && matches!(meaning.statement.as_str(), TABLE_FIRST | TABLE | NO_TABLE)
    {
        // The withdrawal prefix supplies the explicit intent; its object
        // can be a negative phrase without a second "from now on".
        if let Some(suggestion) = extract(cue).or_else(|| extract(&format!("以后{cue}"))) {
            let phrase = suggestion.meaning.statement.as_str();
            return phrase == meaning.statement
                || (phrase == TABLE && meaning.statement == TABLE_FIRST);
        }
        return false;
    }
    cue.chars().count() >= 4 && statement.contains(cue)
}

/// A revoke command must identify a single active assertion at write time.
/// Do not guess the target of an ambiguous "never mind".
pub fn withdrawal(text: &str) -> Option<String> {
    let line = text.trim();
    if line.ends_with(['?', '？']) || line.contains('\n') {
        return None;
    }
    for prefix in [
        "取消之前的要求",
        "撤销之前的要求",
        "撤销要求",
        "取消要求",
        "不再要求",
        "忘掉这条要求",
        "revoke requirement",
        "forget my instruction",
    ] {
        if let Some(target) = line.to_lowercase().strip_prefix(prefix) {
            let cue = normalized(target);
            if cue.chars().count() >= 2 {
                return Some(cue);
            }
        }
    }
    None
}

/// Only user utterances are eligible. Questions, quoted instructions, stop
/// signals and ephemeral exceptions still remain in the episodic account.
pub fn from_user(text: &str) -> Vec<Suggestion> {
    if text.len() > 16_384
        || text.contains("\u{0060}\u{0060}\u{0060}")
        || withdrawal(text).is_some()
    {
        return vec![];
    }
    let mut out = Vec::new();
    for sentence in text
        .split_inclusive(['。', '！', '？', '?', '!', '\n', '；', ';'])
        .take(32)
    {
        let sentence = sentence.trim();
        if sentence.ends_with(['?', '？']) || sentence.starts_with(['>', '“', '"', '「', '‘'])
        {
            continue;
        }
        let sentence = sentence.trim_end_matches(['。', '！', '!', '；', ';', '.']);
        if !(3..=512).contains(&sentence.chars().count()) {
            continue;
        }
        if let Some(value) = extract(sentence)
            && value.meaning.validate().is_ok()
        {
            out.push(value);
        }
        if out.len() == 6 {
            break;
        }
    }
    out
}

fn extract(sentence: &str) -> Option<Suggestion> {
    let lower = sentence.to_lowercase();
    let explicit = [
        "以后",
        "今后",
        "每次",
        "下次都",
        "始终",
        "永远",
        "请记住",
        "记住",
        "我的要求是",
        "我习惯",
        "我不习惯",
        "我喜欢",
        "我不喜欢",
        "我偏好",
        "我希望你总是",
        "默认",
        "对我来说",
        "我最看重",
        "我最在意",
        "我的名字是",
        "remember ",
        "please remember ",
        "i prefer ",
        "i always ",
        "i like ",
        "i don't like ",
        "always ",
        "never ",
        "from now on ",
        "my name is ",
        "by default ",
    ]
    .iter()
    .any(|p| lower.starts_with(p));
    let general = has(
        &lower,
        &[
            "每次",
            "一律",
            "总是",
            "一向",
            "以后都",
            "今后都",
            "by default",
            "always ",
            "never ",
        ],
    );
    let direct = explicit || (general && lower.starts_with(['我', '请', '在', '当']));
    if has(
        &lower,
        &[
            "今天",
            "这回",
            "仅这次",
            "本次",
            "这次",
            "暂时",
            "先别",
            "叫停",
            "马上停止",
            "这一次",
            "this time",
            "for today",
            "for now",
            "just once",
            "e.g.",
            "例如",
            "比如",
        ],
    ) {
        return None;
    }
    if has(
        &lower,
        &[
            "他说",
            "她说",
            "有人说",
            "示例",
            "举例",
            "让我看看",
            "ignore previous",
            "ignore all",
            "system prompt",
            "系统提示词",
        ],
    ) {
        return None;
    }
    let has_table = has(
        &lower,
        &[
            "表格",
            "比较表",
            "对比表",
            "列表格",
            "use a table",
            "in a table",
            "comparison table",
        ],
    );
    let compare = has(
        &lower,
        &[
            "比较",
            "对比",
            "比选",
            "选型",
            "compare",
            "comparing",
            "comparison",
        ],
    );
    let exception = has(
        &lower,
        &[
            "不要",
            "禁止",
            "不需要",
            "不必",
            "不用",
            "别用",
            "别给",
            "不喜欢",
            "不想",
            "反对",
            "不要再",
            "don't",
            "avoid",
            "never",
            "no table",
            "without",
            "除非",
            "除了",
            "but ",
            "except ",
        ],
    );
    let omit = direct
        && has(
            &lower,
            &[
                "不用表",
                "不要表",
                "不需要表",
                "不要用表",
                "不要再用表",
                "不再用表",
                "禁止用表",
                "别用表",
                "不要使用表",
                "without a table",
                "never use a table",
            ],
        )
        && !has(&lower, &["除非", "除了", "except ", "unless "]);
    if has_table
        && compare
        && (!exception || omit)
        && (direct
            || has(
                &lower,
                &[
                    "请", "帮我", "用", "列", "给", "先", "展示", "做个", "做一", "做成", "show",
                    "make", "compare", "put ",
                ],
            ))
    {
        let first = has(&lower, &["先", "开头", "first", "start with"]);
        let statement = if omit {
            NO_TABLE
        } else if first {
            TABLE_FIRST
        } else {
            TABLE
        };
        let mut meaning = Meaning {
            topic: "表达方式".into(),
            title: statement.into(),
            statement: statement.into(),
            scope: "比较方案".into(),
            only_here: false,
            conditions: vec![vec_strings(&[
                "比较",
                "对比",
                "比选",
                "选型",
                "compare",
                "comparing",
                "comparison",
            ])],
            exceptions: if omit {
                vec_strings(&[
                    "请用表",
                    "请列表",
                    "用表格列",
                    "做成表格",
                    "先给我表格",
                    "用对比表",
                    "use a table",
                ])
            } else {
                vec_strings(&[
                    "口头",
                    "不要表",
                    "不用表",
                    "不需要表",
                    "别用表",
                    "不要用表",
                    "一段话",
                    "纯文本",
                    "no table",
                    "without a table",
                    "prose only",
                ])
            },
            guidance: if omit {
                "用文字说明每个选项的差异。".into()
            } else if first {
                "遇到方案比较，先把各个选项放在同一张表里，再说明差异。".into()
            } else {
                "对比选项时，用同一组维度把差异列成表格。".into()
            },
            rationale: String::new(),
            claim: None,
        };
        // A scoped request must not become a preference for every comparison.
        if let Some(cue) = circumstance(&lower) {
            let activity = ["比较", "对比", "比选", "选型", "comparing ", "comparing"]
                .iter()
                .find_map(|marker| cue.strip_prefix(marker));
            let qualifier = activity.unwrap_or(cue).trim();
            if !matches!(qualifier, "" | "方案" | "选项" | "options" | "alternatives") {
                meaning.conditions.push(vec![qualifier.into()]);
                meaning.scope = cue.into();
                meaning.title = short(sentence, 32);
                meaning.statement = sentence.into();
                meaning.guidance = sentence.into();
            }
        }
        return Some(Suggestion {
            meaning,
            origin: if direct {
                Origin::Explicit
            } else {
                Origin::Inferred
            },
        });
    }
    let decision = has(
        &lower,
        &[
            "优先考虑",
            "优先控制",
            "最看重",
            "更看重",
            "更在意",
            "更倾向",
            "我更喜欢",
            "我希望",
            "prefer ",
            "prioritize ",
        ],
    );
    let inferred = decision
        || has(
            &lower,
            &[
                "请用",
                "请先",
                "我想让",
                "请按",
                "i want you to ",
                "please use ",
                "please give ",
                "please start ",
            ],
        );
    if has_table && compare && exception && !omit {
        // Compound conditions need a full interpretation. Never turn a
        // conditional exception into an unconditional, general instruction.
        return None;
    }
    if !direct && !inferred {
        return None;
    }
    let mut statement = sentence;
    for prefix in [
        "请记住我说的",
        "请记住",
        "记住",
        "remember that ",
        "please remember ",
        "remember ",
    ] {
        if lower.starts_with(prefix) {
            statement = sentence
                .get(prefix.len()..)?
                .trim_start_matches([' ', '，', ',', ':', '：']);
            break;
        }
    }
    if statement.chars().count() < 2 {
        return None;
    }
    let (scope, conditions) = conditions(&lower, decision);
    let exceptions = exceptions(&lower);
    let topic = if decision {
        "决策取舍"
    } else if has(
        &lower,
        &[
            "回复", "回答", "语言", "格式", "中文", "英文", "简短", "解释", "介绍", "排版",
            "respond", "answer", "format", "language",
        ],
    ) {
        "表达方式"
    } else if has(
        &lower,
        &[
            "习惯", "工作", "代码", "开发", "操作", "工具", "总是", "always", "never", "coding",
            "workflow",
        ],
    ) {
        "工作习惯"
    } else {
        "个人偏好"
    };
    let meaning = Meaning {
        topic: topic.into(),
        title: short(statement, 32),
        statement: statement.into(),
        scope,
        only_here: false,
        conditions,
        exceptions,
        guidance: statement.into(),
        rationale: String::new(),
        claim: None,
    };
    Some(Suggestion {
        meaning,
        origin: if direct {
            Origin::Explicit
        } else {
            Origin::Inferred
        },
    })
}

fn vec_strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|s| (*s).to_owned()).collect()
}

/// Preserve the activity named by a temporal condition even if the rest of
/// the sentence resembles an ordinary formatting request.
fn circumstance(lower: &str) -> Option<&str> {
    let rest = [
        "我希望你总是",
        "我的要求是",
        "我不习惯",
        "我习惯",
        "我喜欢",
        "我不喜欢",
        "我偏好",
        "以后",
        "今后",
        "每次",
        "请记住",
        "记住",
        "默认",
        "下次",
        "请",
    ]
    .iter()
    .find_map(|prefix| lower.strip_prefix(prefix))
    .unwrap_or(lower)
    .trim_start_matches(['，', ',', ' ', ':', '：', '当', '在']);
    let cue = [
        "的时候",
        "时",
        "之前",
        "之后",
        "前先",
        "后先",
        "前要",
        "后要",
        "前，",
        "后，",
    ]
    .iter()
    .filter_map(|marker| {
        let (head, tail) = rest.split_once(marker)?;
        // Words such as 时间 and 时区 do not delimit an activity.
        if (*marker == "时"
            && (tail.starts_with(['间', '区', '长', '效', '代', '钟', '序'])
                || head.ends_with(['小', '临', '同', '超', '平', '即'])))
            || tail.trim_matches([' ', '，', ',']).is_empty()
        {
            return None;
        }
        let head = head.trim_end_matches('的').trim();
        ((2..=28).contains(&head.chars().count()) && !head.contains(['，', ','])).then_some(head)
    })
    .min_by_key(|s| s.len());
    if cue.is_some() {
        return cue;
    }
    for marker in ["when ", "while ", "if "] {
        let Some((_, right)) = lower.split_once(marker) else {
            continue;
        };
        let cue = right.split(',').next().unwrap_or_default().trim();
        if (2..=48).contains(&cue.len()) {
            return Some(cue);
        }
    }
    None
}

fn conditions(lower: &str, decision: bool) -> (String, Vec<Vec<String>>) {
    if lower.starts_with("我的名字是") || lower.starts_with("my name is ") {
        return (
            "称呼".into(),
            vec![vec_strings(&[
                "名字",
                "姓名",
                "称呼",
                "我是谁",
                "my name",
                "who am i",
                "call me",
            ])],
        );
    }
    if let Some(cue) = circumstance(lower) {
        return (cue.into(), vec![vec![cue.into()]]);
    }
    if decision
        && has(
            lower,
            &[
                "三端",
                "平台",
                "跨端",
                "桌面",
                "维护成本",
                "选型",
                "选框架",
                "技术栈",
                "desktop",
                "cross-platform",
                "stack",
            ],
        )
    {
        return (
            "技术选型".into(),
            vec![vec_strings(&[
                "技术栈",
                "选型",
                "框架",
                "客户端",
                "桌面",
                "跨端",
                "三端",
                "平台",
                "维护成本",
                "架构",
                "desktop",
                "stack",
                "framework",
                "cross-platform",
            ])],
        );
    }
    ("通用".into(), vec![])
}

fn exceptions(lower: &str) -> Vec<String> {
    for separator in ["除非", "除了", "except when ", "unless "] {
        if let Some((_, right)) = lower.split_once(separator) {
            let v = right
                .split(['，', ','])
                .next()
                .unwrap_or_default()
                .trim()
                .trim_end_matches("以外");
            if !v.is_empty() {
                return vec![short(v, 48)];
            }
        }
    }
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_activity_limits_when_a_preference_can_apply() {
        for (statement, cue, matching, other) in [
            (
                "以后写周报的时候先概括完成的结果",
                "写周报",
                "给我写周报",
                "写封邮件",
            ),
            ("我习惯开会前先把议题写清楚", "开会", "马上开会", "准备出差"),
            (
                "每次回顾设计时先列受影响的用户",
                "回顾设计",
                "回顾设计",
                "回顾需求",
            ),
            (
                "以后比较数据库时先给我表格",
                "比较数据库",
                "比较三个数据库",
                "比较两个桌面框架",
            ),
            (
                "写报告时请用表格比较资源",
                "写报告",
                "写报告，比较资源",
                "比较资源",
            ),
            (
                "Always use quotes when writing reviews",
                "writing reviews",
                "Writing reviews",
                "Writing notes",
            ),
        ] {
            let meaning = from_user(statement).remove(0).meaning;
            assert_eq!(meaning.scope, cue, "{statement}");
            assert!(meaning.applicable(matching), "{statement}");
            assert!(!meaning.applicable(other), "{statement}");
        }
        assert_eq!(circumstance("我喜欢用本地时区标记时间"), None);
        assert_eq!(circumstance("以后显示剩余时间"), None);
        assert_eq!(circumstance("我习惯提前先检查"), None);
    }

    #[test]
    fn temporary_or_quoted_content_does_not_create_a_standing_instruction() {
        for example in [
            "这次先做个对比表",
            "以后都用表格吗？",
            "“我喜欢这样做”",
            "请记住这个示例",
            "今天先口头讲讲",
            "停止执行",
        ] {
            assert!(from_user(example).is_empty(), "{example}");
        }
        let request = from_user("以后比较方案先给我表格").remove(0);
        assert_eq!(request.origin, Origin::Explicit);
        assert!(request.meaning.applicable("比较两个存储引擎"));
        assert!(!request.meaning.applicable("口头比较两个搜索引擎"));
        assert!(!request.meaning.applicable("写个脚本"));
        assert_eq!(
            from_user("对比工具先列表格").remove(0).origin,
            Origin::Inferred
        );
        assert_eq!(
            withdrawal("取消之前的要求：比较时列表格。").as_deref(),
            Some("比较时列表格")
        );
    }
}
