//! Attribution precedes emotion. A complaint about a failing tool does not
//! imply that the user rejected the assistant's work.

use crate::{Id, text::contains_any};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Assessment {
    Rejected,
    Accepted,
    Clarification,
    NewGoal,
    Stop,
    Correction,
    ExecutionError,
    External,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Emotion {
    Angry,
    Frustrated,
    Surprised,
    Pleased,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    Answer,
    Approach,
    Result,
    External,
    #[default]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Judge {
    #[default]
    Local,
    SystemOne,
    User,
}

/// Offsets are Unicode scalar offsets into the original message. No second
/// plaintext copy of the quoted fragment survives an erase operation.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Feedback {
    pub start: u32,
    pub end: u32,
    pub action: Option<Id>,
    pub target: Target,
    pub assessment: Assessment,
    pub emotion: Emotion,
    pub intensity: u8,
    pub judge: Judge,
}

impl Feedback {
    pub fn rejects_action(&self, action: Id) -> bool {
        self.action == Some(action)
            && matches!(
                self.target,
                Target::Answer | Target::Approach | Target::Result
            )
            && self.assessment == Assessment::Rejected
    }
}

/// Only an unresolved rejection of the actual preceding action warrants
/// broadening the search. Replays are handled by the source identity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Response {
    Stop,
    ApplyCorrection,
    FixExecution,
    Expand,
    #[default]
    Normal,
}

pub fn response(parts: &[Feedback], action: Option<Id>) -> Response {
    let has = |value| parts.iter().any(|f| f.assessment == value);
    if has(Assessment::Stop) {
        return Response::Stop;
    }
    if has(Assessment::Correction) {
        return Response::ApplyCorrection;
    }
    if has(Assessment::ExecutionError) {
        return Response::FixExecution;
    }
    if action.is_some_and(|id| parts.iter().any(|f| f.rejects_action(id))) {
        return Response::Expand;
    }
    Response::Normal
}

fn tone(s: &str) -> (Emotion, u8) {
    if contains_any(
        s,
        &["愤怒", "气死", "火大", "他妈", "狗屎", "angry", "furious"],
    ) {
        (Emotion::Angry, 95)
    } else if contains_any(
        s,
        &[
            "无语",
            "失望",
            "太差",
            "受够",
            "不满意",
            "frustrat",
            "disappoint",
        ],
    ) {
        (Emotion::Frustrated, 75)
    } else if contains_any(
        s,
        &["惊讶", "意外", "没想到", "竟然", "surpris", "unexpected"],
    ) {
        (Emotion::Surprised, 75)
    } else if contains_any(s, &["太好了", "非常好", "满意", "great", "excellent"]) {
        (Emotion::Pleased, 65)
    } else {
        (Emotion::Unknown, 0)
    }
}

fn assess(s: &str) -> (Target, Assessment) {
    use Assessment::*;
    let instruction = s.strip_prefix("请").unwrap_or(s).trim_start();
    if matches!(
        instruction,
        "停" | "停下" | "取消" | "stop" | "cancel" | "别做了" | "算了"
    ) || [
        "停止",
        "先停止",
        "立刻停",
        "马上停",
        "赶紧停",
        "先别做",
        "别继续",
        "stop ",
        "cancel ",
    ]
    .iter()
    .any(|prefix| instruction.starts_with(prefix))
        || contains_any(
            s,
            &[
                "立即停止",
                "不用继续",
                "不要继续",
                "先停下",
                "别再做",
                "停一下",
                "停止执行",
                "stop doing",
                "please stop",
                "do not continue",
                "don't continue",
            ],
        )
    {
        return (Target::Approach, Stop);
    }
    if contains_any(
        s,
        &[
            "换个话题",
            "另一个任务",
            "新任务",
            "接下来请",
            "new topic",
            "different task",
            "change of plan",
        ],
    ) {
        return (Target::Unknown, NewGoal);
    }
    if contains_any(
        s,
        &[
            "理解反了",
            "说反了",
            "看反了",
            "顺序反了",
            "读错了",
            "弄反了",
            "got it backwards",
            "misread",
        ],
    ) {
        return (Target::Answer, ExecutionError);
    }
    if contains_any(
        s,
        &[
            "改成",
            "改为",
            "直接用",
            "正确做法是",
            "应该用",
            "你这样不如",
            "就按这个",
            "应该是",
            "use this instead",
            "replace it with",
            "i meant ",
            "actually use ",
        ],
    ) {
        return (Target::Approach, Correction);
    }
    if contains_any(
        s,
        &[
            "接口又",
            "接口挂了",
            "系统又",
            "服务器又",
            "网络又",
            "下载太慢",
            "服务又",
            "断网了",
            "api is down",
            "network failed",
            "the service failed",
            "external error",
        ],
    ) {
        return (Target::External, External);
    }
    if contains_any(
        s,
        &[
            "方法是对的",
            "做法是对的",
            "排查得对",
            "方法对",
            "right approach",
        ],
    ) {
        return (Target::Approach, Accepted);
    }
    if contains_any(
        s,
        &[
            "没必要",
            "没有必要",
            "没意义",
            "方式不对",
            "做法不对",
            "方法不对",
            "不该这样做",
            "不需要这样",
            "wrong approach",
            "unnecessary",
        ],
    ) {
        return (Target::Approach, Rejected);
    }
    if matches!(
        s,
        "不对" | "错了" | "不行" | "错" | "no" | "nope" | "wrong" | "不是" | "不满意"
    ) || contains_any(
        s,
        &[
            "没抓住",
            "没抓到",
            "没理解",
            "没说清",
            "没回答",
            "没解决",
            "没做到",
            "没做好",
            "偏题",
            "答非所问",
            "不够清晰",
            "不满意",
            "回答不对",
            "还是不对",
            "你错",
            "你漏",
            "忽略了",
            "遗漏了",
            "搞错了",
            "完全错误",
            "不符合要求",
            "理解错",
            "你犯了",
            "不是我要",
            "太失败",
            "太糟",
            "根本不",
            "missed the point",
            "you missed",
            "not what i",
            "still wrong",
            "not correct",
            "incorrect",
            "doesn't work",
            "didn't work",
            "not good enough",
            "try again",
        ],
    ) {
        return (Target::Answer, Rejected);
    }
    if matches!(
        s,
        "对" | "对的"
            | "好"
            | "可以"
            | "可以了"
            | "没问题"
            | "ok"
            | "okay"
            | "yes"
            | "perfect"
            | "赞同"
            | "同意"
    ) || contains_any(
        s,
        &[
            "非常好",
            "做得好",
            "这就对了",
            "思路才对",
            "我同意",
            "这样可以",
            "解决了",
            "that's right",
            "that works",
            "looks good",
            "great job",
        ],
    ) {
        return (Target::Answer, Accepted);
    }
    if contains_any(
        s,
        &[
            "为什么",
            "原话",
            "什么意思",
            "解释一下",
            "说详细",
            "再讲",
            "那当时",
            "why ",
            "exact words",
            "what did i",
            "explain",
        ],
    ) {
        return (Target::Answer, Clarification);
    }
    (Target::Unknown, Unknown)
}

/// Offline conservative interpretation. An unknown target stays unknown.
/// Candidate model evaluations can refine this result within the caller's
/// deadline. Local stop/correction signals must never wait for inference.
pub fn classify(text: &str, action: Option<Id>) -> Vec<Feedback> {
    let mut offset = 0;
    let mut parts = Vec::new();
    for segment in text.split_inclusive(['。', '！', '？', '!', '?', '；', ';', '\n', '，', ','])
    {
        let len = segment.chars().count() as u32;
        let s = segment
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase();
        let (target, mut assessment) = assess(&s);
        let (emotion, intensity) = tone(&s);
        let external = target == Target::External
            || (target == Target::Unknown
                && parts
                    .last()
                    .is_some_and(|p: &Feedback| p.target == Target::External));
        if external {
            assessment = Assessment::External
        }
        if !s.is_empty() && (assessment != Assessment::Unknown || emotion != Emotion::Unknown) {
            parts.push(Feedback {
                start: offset,
                end: offset + len,
                action: if external || target == Target::Unknown {
                    None
                } else {
                    action
                },
                target: if external { Target::External } else { target },
                assessment,
                emotion,
                intensity,
                judge: Judge::Local,
            });
        }
        offset += len;
        if parts.len() >= 64 {
            break;
        }
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejection_is_not_the_same_as_a_negative_tone() {
        let action = Some(Id::new_v4());
        for (s, expected) in [
            ("你还是没抓住我最在意的点", Response::Expand),
            ("You missed the point.", Response::Expand),
            ("我当时的原话是什么？", Response::Normal),
            ("你理解反了", Response::FixExecution),
            ("没必要，你这样不如先选tauri", Response::ApplyCorrection),
            ("这个不行", Response::Normal),
            ("你又做得很好", Response::Normal),
            (
                "接口又挂了，真无语。你刚才的排查方法是对的",
                Response::Normal,
            ),
            ("立刻停下，不要继续。", Response::Stop),
            ("请停止实验。", Response::Stop),
            ("不要停止实验。", Response::Normal),
            ("Can you explain why the process stopped?", Response::Normal),
        ] {
            assert_eq!(response(&classify(s, action), action), expected, "{s}")
        }
        assert_eq!(
            classify("可以了", action)[0].assessment,
            Assessment::Accepted
        );
        assert_ne!(classify("不满意", action)[0].emotion, Emotion::Pleased);
        let parts = classify("你没抓住重点", None);
        assert_eq!(response(&parts, None), Response::Normal);
        assert_eq!(response(&parts, action), Response::Normal);
    }
    #[test]
    fn mixed_feedback_preserves_target_and_offsets() {
        let id = Id::new_v4();
        let f = classify("接口又挂了，真无语。你刚才的排查方法是对的", Some(id));
        assert_eq!(f[1].emotion, Emotion::Frustrated);
        assert_eq!(f[1].action, None);
        assert_eq!(f[2].action, Some(id));
        assert_eq!(f[2].assessment, Assessment::Accepted);
        assert_eq!(f[2].start, 10);
    }
}
