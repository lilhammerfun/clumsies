//! SystemOne Choice and Score. Validate the provider's actual choice and
//! all probability keys before interpreting any answer.
use super::{Endpoint, Error, Result};
use crate::personal::observation::Judgment;
use clumsies_memory::{
    Id,
    feedback::{Assessment, Emotion, Feedback, Judge, Target},
    text,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(in crate::personal) struct Exchange<'a> {
    pub settings: Id,
    pub action: Id,
    pub version: Id,
    pub goal: &'a str,
    pub previous: &'a str,
    pub outcome: Option<&'a str>,
    pub expectation: Option<&'a str>,
    pub reply: &'a str,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Question {
    Choice {
        instructions: &'static str,
        criteria: BTreeMap<&'static str, &'static str>,
    },
    Score {
        instructions: &'static str,
        criteria: &'static [&'static str],
    },
}
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Answer {
    Choice {
        choice: String,
        probabilities: BTreeMap<String, f64>,
    },
    Score {
        score: f64,
        legend: BTreeMap<String, String>,
        probabilities: BTreeMap<String, f64>,
    },
}
#[derive(Serialize)]
struct Decision {
    state: String,
    questions: BTreeMap<&'static str, Question>,
}
#[derive(Deserialize)]
struct Response {
    answers: BTreeMap<String, Answer>,
    #[serde(default)]
    state_truncated: bool,
}

impl Decision {
    fn new(input: &Exchange<'_>, part: &str) -> Self {
        // Keep the evaluated clause unambiguous. Sending the entire reply
        // again for each clause can reverse independent judgments.
        let mut fields = BTreeMap::from([
            ("action", text::short(input.previous, 360)),
            ("goal", text::short(input.goal, 160)),
            ("reply", text::short(part, 480)),
        ]);
        if let Some(v) = input.outcome {
            fields.insert("result", text::short(v, 240));
            if let Some(v) = input.expectation {
                fields.insert("expectation", text::short(v, 160));
            }
        }
        let state = serde_json::json!(fields).to_string();
        let mut questions = BTreeMap::from([
            (
                "target",
                Question::Choice {
                    instructions: "用户在回应谁？",
                    criteria: BTreeMap::from([
                        ("answer", "助手的回答"),
                        ("approach", "助手的做法"),
                        ("result", "助手的工作成果"),
                        ("external", "外部的人或服务"),
                        ("unknown", "全新话题"),
                    ]),
                },
            ),
            (
                "assessment",
                Question::Choice {
                    instructions: "用户最新回复的主要意思是什么？",
                    criteria: BTreeMap::from([
                        ("accepted", "肯定、认可或同意"),
                        ("rejected", "指出回答遗漏重要内容，或遗忘之前的信息"),
                        ("clarification", "追问解释或细节"),
                        ("correction", "提供正确或变更后的信息"),
                        ("external", "描述他人或外部故障"),
                        ("execution_error", "信息齐全，计算或执行出错"),
                        ("new_goal", "转向无关的新任务"),
                        ("unknown", "其他"),
                    ]),
                },
            ),
            (
                "problem",
                Question::Choice {
                    instructions: "用户说的是哪种问题？",
                    criteria: BTreeMap::from([
                        ("gap", "助手遗漏或忘记信息"),
                        ("mistake", "提供的信息没有问题，助手没按要求做"),
                        ("none", "没有指出助手出错"),
                    ]),
                },
            ),
            (
                "emotion",
                Question::Choice {
                    instructions: "用户明确流露出什么情绪？普通陈述和指出不足也可以是中性。",
                    criteria: BTreeMap::from([
                        ("angry", "生气愤怒"),
                        ("frustrated", "无语失望"),
                        ("pleased", "喜悦赞赏"),
                        ("surprised", "惊讶意外"),
                        ("unknown", "平静或不明确"),
                    ]),
                },
            ),
            (
                "intensity",
                Question::Score {
                    instructions: "用户情绪强度",
                    criteria: &["平静", "轻微", "明显", "强烈", "极强"],
                },
            ),
        ]);
        if input.outcome.is_some() {
            questions.insert(
                "consequence",
                Question::Score {
                    instructions: "实际结果影响程度",
                    criteria: &["无", "轻微", "明显", "重大", "严重"],
                },
            );
            if input.expectation.is_some() {
                questions.insert(
                    "surprise",
                    Question::Score {
                        instructions: "结果偏离预期多少？",
                        criteria: &["一致", "稍有偏差", "明显偏差", "差别很大", "完全意外"],
                    },
                );
            }
        }
        Self { state, questions }
    }
    fn validate(&self, r: &Response) -> Result<()> {
        if r.state_truncated || r.answers.len() != self.questions.len() {
            return Err(Error::Integrity);
        }
        for (&id, q) in &self.questions {
            let valid = match (q, r.answers.get(id)) {
                (
                    Question::Choice { criteria, .. },
                    Some(Answer::Choice {
                        choice,
                        probabilities,
                    }),
                ) => {
                    criteria.contains_key(choice.as_str())
                        && probabilities
                            .keys()
                            .map(String::as_str)
                            .eq(criteria.keys().copied())
                        && distribution(probabilities.values().copied())
                }
                (
                    Question::Score { criteria, .. },
                    Some(Answer::Score {
                        score,
                        probabilities,
                        legend,
                    }),
                ) => {
                    legend.len() == criteria.len()
                        && probabilities.len() == criteria.len()
                        && criteria.iter().enumerate().all(|(i, &name)| {
                            legend.get(&i.to_string()).map(String::as_str) == Some(name)
                                && probabilities.contains_key(&i.to_string())
                        })
                        && (0.0..=(criteria.len() - 1) as f64).contains(score)
                        && distribution(probabilities.values().copied())
                }
                _ => false,
            };
            if !valid {
                return Err(Error::Integrity);
            }
        }
        Ok(())
    }
}
fn distribution(probabilities: impl Iterator<Item = f64>) -> bool {
    let mut total = 0.;
    for p in probabilities {
        if !(0.0..=1.0).contains(&p) {
            return false;
        }
        total += p;
    }
    (total - 1.).abs() <= 0.001
}

impl Response {
    fn choice(&self, id: &str) -> &str {
        let minimum = if id == "emotion" { 0.75 } else { 0.5 };
        match self.answers.get(id) {
            // Ties and minority choices cannot establish who was criticized.
            // Preserve an explicit unknown even if it has the largest share.
            Some(Answer::Choice {
                choice,
                probabilities,
            }) if probabilities.get(choice).is_some_and(|p| *p > minimum) => choice,
            _ => "unknown",
        }
    }
    // Mutually exclusive aspects can jointly establish attribution without
    // inventing which aspect of the assistant's work the user meant.
    fn addresses_action(&self) -> bool {
        let Some(Answer::Choice { probabilities, .. }) = self.answers.get("target") else {
            return false;
        };
        ["answer", "approach", "result"]
            .iter()
            .filter_map(|name| probabilities.get(*name))
            .sum::<f64>()
            >= 0.8
    }
    fn score(&self, id: &str) -> Option<u8> {
        match self.answers.get(id) {
            Some(Answer::Score { score, legend, .. }) => {
                Some((100. * score / (legend.len() - 1) as f64).round() as u8)
            }
            _ => None,
        }
    }
    fn feedback(&self, id: Id, start: u32, end: u32) -> Feedback {
        let target = match self.choice("target") {
            "answer" => Target::Answer,
            "approach" => Target::Approach,
            "result" => Target::Result,
            "external" => Target::External,
            _ if self.addresses_action() => Target::Action,
            _ => Target::Unknown,
        };
        let assessment = match (target, self.choice("assessment")) {
            (Target::External, _) | (_, "external") => Assessment::External,
            (_, "new_goal") => Assessment::NewGoal,
            (Target::Unknown, _) => Assessment::Unknown,
            (_, "accepted") => Assessment::Accepted,
            // The cause can veto an expansion, never initiate one. A
            // complaint about execution does not call for more evidence.
            (_, "rejected") => match self.choice("problem") {
                "mistake" => Assessment::ExecutionError,
                "none" => Assessment::Unknown,
                _ => Assessment::Rejected,
            },
            (_, "correction") => Assessment::Correction,
            (_, "execution_error") => Assessment::ExecutionError,
            (_, "clarification") => Assessment::Clarification,
            _ => Assessment::Unknown,
        };
        let emotion = match self.choice("emotion") {
            "angry" => Emotion::Angry,
            "frustrated" => Emotion::Frustrated,
            "surprised" => Emotion::Surprised,
            "pleased" => Emotion::Pleased,
            _ => Emotion::Unknown,
        };
        let action = (!matches!(
            assessment,
            Assessment::External | Assessment::Unknown | Assessment::NewGoal
        ))
        .then_some(id);
        let intensity = if emotion == Emotion::Unknown {
            0
        } else {
            self.score("intensity").unwrap_or_default()
        };
        Feedback {
            start,
            end,
            action,
            target,
            assessment,
            emotion,
            intensity,
            judge: Judge::SystemOne,
        }
    }
}

impl Endpoint {
    async fn decision(&self, query: &Decision) -> Result<Response> {
        #[derive(Serialize)]
        struct Input<'a> {
            #[serde(skip_serializing_if = "Option::is_none")]
            model: Option<&'a str>,
            #[serde(flatten)]
            decision: &'a Decision,
        }
        let response = self
            .ask(&Input {
                model: self.model.as_deref(),
                decision: query,
            })
            .await?;
        query.validate(&response)?;
        Ok(response)
    }

    /// Decide only whether a same-name mention contains distinguishing
    /// context. The classifier never receives the private candidate list
    /// and cannot select, create or merge a node.
    pub(in crate::personal) async fn distinguishes(&self, message: &str) -> Result<bool> {
        let query = Decision {
            state: serde_json::json!({"message": text::short(message, 480)}).to_string(),
            questions: BTreeMap::from([(
                "reference",
                Question::Choice {
                    instructions: "消息有没有说明指的是哪一个同名对象？",
                    criteria: BTreeMap::from([
                        ("specific", "用职业、组织、负责的项目等已有关系指明了身份"),
                        ("missing", "只说名字或新发生的事，没有区分身份"),
                        ("unknown", "不确定"),
                    ]),
                },
            )]),
        };
        let answer = self.decision(&query).await?;
        Ok(answer.choice("reference") == "specific")
    }

    #[cfg(test)]
    pub(in crate::personal) async fn judge(&self, input: &Exchange<'_>) -> Result<Judgment> {
        self.judge_while(input, || async { Ok(true) }).await
    }

    pub(super) async fn judge_while<F, Fut>(
        &self,
        input: &Exchange<'_>,
        mut current: F,
    ) -> Result<Judgment>
    where
        F: FnMut() -> Fut,
        Fut: Future<Output = Result<bool>>,
    {
        let mut result = Judgment {
            settings: input.settings,
            action: input.action,
            version: input.version,
            feedback: vec![],
            surprise: None,
            consequence: None,
        };
        let mut start = 0;
        let mut quotes = text::Quotations::default();
        // Bound fan-out and preserve exact offsets. One outer time limit
        // covers every fragment. A late classifier cannot extend retrieval.
        for fragment in input
            .reply
            .split_inclusive(['。', '!', '！', '？', '?', '；', ';', '\n'])
            .take(4)
        {
            let end = start + fragment.chars().count() as u32;
            if quotes.outside(fragment).chars().any(char::is_alphanumeric) {
                if !result.feedback.is_empty() && !current().await? {
                    return Err(Error::Denied);
                }
                let query = Decision::new(input, fragment);
                let answer = self.decision(&query).await?;
                result
                    .feedback
                    .push(answer.feedback(input.action, start, end));
                result.surprise = result.surprise.max(answer.score("surprise"));
                result.consequence = result.consequence.max(answer.score("consequence"));
            }
            start = end;
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prediction(p: [f64; 5], emotion: f64, problem: &str) -> Feedback {
        let answer: Response = serde_json::from_value(serde_json::json!({"answers": {
            "target":{"type":"choice","choice":"answer","probabilities":{
                "answer":p[0],"result":p[1],"approach":p[2],"external":p[3],"unknown":p[4]
            }},
            "assessment":{"type":"choice","choice":"rejected","probabilities":{"rejected":0.98,"unknown":0.02}},
            "problem":{"type":"choice","choice":problem,"probabilities":{
                "gap":u8::from(problem=="gap"),"mistake":u8::from(problem=="mistake"),"none":u8::from(problem=="none")
            }},
            "emotion":{"type":"choice","choice":"angry","probabilities":{"angry":emotion,"unknown":1.0-emotion}},
            "intensity":{"type":"score","score":1.0,"legend":{"0":"none","1":"strong"},"probabilities":{"0":0.0,"1":1.0}}
        }})).unwrap();
        answer.feedback(Id::new_v4(), 0, 5)
    }

    #[test]
    fn pooled_attribution_requires_strong_evidence_and_does_not_guess_emotion() {
        let clear = prediction([0.4, 0.25, 0.24, 0.04, 0.07], 0.75, "gap");
        assert_eq!(clear.target, Target::Action);
        assert_eq!(clear.assessment, Assessment::Rejected);
        assert_eq!(clear.emotion, Emotion::Unknown);
        assert_eq!(clear.intensity, 0);
        let weak = prediction([0.4, 0.21, 0.18, 0.2, 0.01], 0.80, "gap");
        assert_eq!(weak.target, Target::Unknown);
        assert_eq!(weak.assessment, Assessment::Unknown);
        assert_eq!(weak.action, None);
        assert_eq!(weak.emotion, Emotion::Angry);
        assert_eq!(weak.intensity, 100);
    }

    #[test]
    fn execution_mistakes_and_conflicting_judgments_veto_expansion() {
        let answer = [1., 0., 0., 0., 0.];
        let mistake = prediction(answer, 0.95, "mistake");
        assert_eq!(mistake.assessment, Assessment::ExecutionError);
        let conflict = prediction(answer, 0.95, "none");
        assert_eq!(conflict.assessment, Assessment::Unknown);
        assert!(conflict.action.is_none());
    }

    #[test]
    fn truncated_or_malformed_distributions_never_establish_identity() {
        let query = Decision {
            state: "".into(),
            questions: BTreeMap::from([(
                "reference",
                Question::Choice {
                    instructions: "choose",
                    criteria: BTreeMap::from([("specific", "present"), ("missing", "absent")]),
                },
            )]),
        };
        for (truncated, value, valid) in
            [(true, 0.1, false), (false, 0.4, false), (false, 0.1, true)]
        {
            let answer: Response = serde_json::from_value(serde_json::json!({
                "state_truncated":truncated,
                "answers":{"reference":{"type":"choice","choice":"specific",
                    "probabilities":{"specific":0.9,"missing":value}}}
            }))
            .unwrap();
            assert_eq!(query.validate(&answer).is_ok(), valid);
        }
    }
}
