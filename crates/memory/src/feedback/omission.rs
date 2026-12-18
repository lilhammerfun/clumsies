//! Attribute a reported gap to the preceding answer. A missing item in
//! someone else's work, a reminder and a quotation have different owners.
use crate::text::contains_any;

const PREVIOUS: &[&str] = &[
    "以前", "之前", "此前", "上次", "上回", "原来", "先前", "刚才",
];

fn commitment(s: &str) -> bool {
    contains_any(s, &["说过", "约定过", "强调过", "提醒过"])
        || contains_any(s, PREVIOUS) && contains_any(s, &["要求", "约定", "强调", "提醒", "商量"])
}

fn deliverable(s: &str) -> bool {
    contains_any(
        s,
        &[
            "清单",
            "列表",
            "名单",
            "回复",
            "回答",
            "答案",
            "总结",
            "报告",
            "文档",
            "文件名",
            "这份",
            "这一版",
            "刚才的结论",
        ],
    )
}

fn addressee(s: &str) -> bool {
    // A recipient is not necessarily the subject of the predicate.
    let Some((before, after)) = s.rsplit_once('你') else {
        return false;
    };
    !before.ends_with(['给', '对', '让', '问', '跟', '替', '帮'])
        && !["同事", "朋友", "们公司", "们团队"]
            .iter()
            .any(|w| after.starts_with(w))
        && !after.ends_with(['我', '他', '她'])
}

/// The speaker may be asking about an omission or explicitly denying one.
fn hypothetical_or_denied(s: &str) -> bool {
    contains_any(
        s,
        &[
            "如果",
            "要是",
            "假如",
            "是否",
            "有没有",
            "会不会",
            "别忘",
            "别漏",
            "不要漏",
            "不要忘",
            "没漏",
            "没遗漏",
            "没有遗漏",
            "没什么遗漏",
            "没有漏",
            "没有忘",
            "没忘",
            "没有忽略",
            "不是你",
            "翻译",
            "if you ",
            "don't forget",
            "do not forget",
            "whether you ",
            "you didn't",
        ],
    ) || s.contains("提醒我")
        || s.starts_with("提醒")
}

// In a negative 把/将 construction the missing object is between the
// negation and the verb. A constraint about how to format it is different.
fn excluded_object(s: &str) -> bool {
    ["没把", "没有把", "没将", "没有将"].iter().any(|marker| {
        s.split_once(marker).is_some_and(|(who, predicate)| {
            addressee(who)
                && contains_any(
                    predicate,
                    &[
                        "写进", "列入", "列出", "算进", "算上", "计入", "纳入", "包含", "加进",
                        "考虑",
                    ],
                )
        })
    })
}

/// Locate the gap before looking for a subject. In “我忘了告诉你” the
/// assistant receives new information, while “你忘了我说过的” is feedback.
pub(super) fn reported(s: &str) -> bool {
    if hypothetical_or_denied(s) {
        return false;
    }
    if excluded_object(s)
        || ["you forgot ", "you left out ", "you overlooked "]
            .iter()
            .any(|w| s.starts_with(w))
    {
        return true;
    }
    let predicates = [
        "忘了",
        "忘记",
        "漏了",
        "漏掉了",
        "遗漏了",
        "漏看了",
        "漏算了",
        "忽略了",
        "落下了",
        "没提",
        "没考虑",
        "没算进",
        "没算上",
        "没有考虑",
        "没有提",
        "没有算进",
        "没有算上",
        "未提",
        "只字未提",
        "没包含",
        "没有包含",
    ];
    let shortage = ["少了", "还缺", "缺少", "还差", "找不到"];
    let Some((index, word)) = predicates
        .iter()
        .chain(&shortage)
        .filter_map(|word| s.find(word).map(|index| (index, *word)))
        .min_by_key(|p| p.0)
    else {
        return false;
    };
    if matches!(word, "没提" | "没有提" | "未提")
        && s[index + word.len()..].starts_with(['醒', '供', '前', '交', '高', '取', '示'])
    {
        return false;
    }
    let subject = &s[..index];
    if addressee(subject) {
        return true;
    }
    if subject.starts_with(['我', '他', '她']) && !commitment(subject)
        || contains_any(
            subject,
            &["同事", "朋友", "服务商", "对方", "别人", "供应商"],
        )
    {
        return false;
    }
    if deliverable(subject) || commitment(subject) {
        return true;
    }
    if shortage.contains(&word) {
        return false;
    }
    // Allow an elided subject for an unqualified criticism. Reserve the
    // imperative “忘记…” for an explicit request to forget something.
    let implied = subject
        .trim_start_matches("还是")
        .trim_start_matches("仍然")
        .trim_start_matches("依然")
        .trim_matches(['还', '又', '再', '却', '都', '竟', '也']);
    if implied.is_empty() {
        return word != "忘记" || !subject.is_empty() || s.starts_with("忘记了");
    }
    contains_any(subject, PREVIOUS) && contains_any(word, &["没", "未"])
}

pub(super) fn contrast(clause: &str, next: &str) -> bool {
    if hypothetical_or_denied(clause) || hypothetical_or_denied(next) {
        return false;
    }
    if clause.starts_with("你只") {
        return contains_any(next, PREVIOUS) && next.contains('呢');
    }
    // An isolated follow-up (“那重量呢”) can be a new request. Require
    // an earlier commitment or an explicit contrast with the answer.
    if clause.ends_with('呢') && next.contains("不是") && commitment(next) {
        return true;
    }
    if contains_any(clause, &["也得", "也要", "也需要", "都要", "也应该"])
        && ["你只", "你怎么只", "你却只", "怎么只"]
            .iter()
            .any(|w| next.starts_with(w))
    {
        return true;
    }
    if !commitment(clause) {
        return false;
    }
    ["这里", "这次", "现在", "这份回答里", "这条", "这一点"]
        .iter()
        .any(|prefix| {
            next.strip_prefix(prefix).is_some_and(|rest| {
                reported(rest.trim_start_matches("怎么")) || rest.starts_with("没了")
            })
        })
}
