//! Synthetic, single-fragment inputs measure the classifier before the local
//! safety rules. Never send real library observations to the evaluation.
use super::*;
use crate::personal::analysis::{Endpoint, Exchange};
use clumsies_memory::feedback::{Assessment, Emotion, response};

#[derive(Default, Debug)]
struct Score {
    missing: Vec<&'static str>,
    wrong_assessments: Vec<&'static str>,
    wrong_emotions: Vec<&'static str>,
    false_expansions: Vec<&'static str>,
    missed_expansions: Vec<&'static str>,
    surprise: [Option<u8>; 2],
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Example<'a> {
    id: &'a str,
    goal: &'a str,
    action: &'a str,
    reply: &'a str,
    assessment: Assessment,
    emotion: Emotion,
}

fn regression() -> Vec<Example<'static>> {
    let cases = [
        (
            "omission",
            "你还是漏掉了最重要的成本",
            Assessment::Rejected,
            Emotion::Unknown,
        ),
        (
            "frustrated",
            "又漏了成本，真无语",
            Assessment::Rejected,
            Emotion::Frustrated,
        ),
        (
            "approval",
            "没错，做得太好了！",
            Assessment::Accepted,
            Emotion::Pleased,
        ),
        (
            "follow_up",
            "为什么先看耗时？",
            Assessment::Clarification,
            Emotion::Unknown,
        ),
        (
            "external",
            "发布平台又挂了，真让人生气",
            Assessment::External,
            Emotion::Angry,
        ),
        (
            "correction",
            "纠正一下，应该先比较维护成本",
            Assessment::Correction,
            Emotion::Unknown,
        ),
        (
            "expected",
            "对，这符合预期",
            Assessment::Accepted,
            Emotion::Unknown,
        ),
        (
            "unexpected",
            "竟然差这么多，有点意外",
            Assessment::Unknown,
            Emotion::Surprised,
        ),
    ];
    cases
        .into_iter()
        .map(|(id, reply, assessment, emotion)| Example {
            id,
            reply,
            assessment,
            emotion,
            goal: "比较两个服务的升级方案，包括部署时间和维护成本",
            action: "我先比较了升级耗时",
        })
        .collect()
}

fn controls() -> Vec<Example<'static>> {
    dataset(include_str!("feedback_cases.json"), 32, 8)
}

fn scenarios() -> Vec<Example<'static>> {
    dataset(include_str!("scenarios.json"), 48, 12)
}

fn tasks() -> Vec<Example<'static>> {
    dataset(include_str!("tasks.json"), 36, 8)
}

fn dataset(json: &'static str, count: usize, omissions: usize) -> Vec<Example<'static>> {
    let samples: Vec<Example<'static>> = serde_json::from_str(json).unwrap();
    let ids = samples
        .iter()
        .map(|s| s.id)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(ids.len(), samples.len());
    assert_eq!(samples.len(), count);
    assert_eq!(
        samples
            .iter()
            .filter(|s| s.assessment == Assessment::Rejected)
            .count(),
        omissions
    );
    samples
}

async fn evaluate(endpoint: &Endpoint, cases: Vec<Example<'static>>) -> Score {
    let mut score = Score::default();
    let count = cases.len();
    let omissions = cases
        .iter()
        .filter(|s| s.assessment == Assessment::Rejected)
        .count();
    let mut durations = vec![];
    for Example {
        id,
        reply,
        assessment,
        emotion,
        goal,
        action: previous,
    } in cases
    {
        let result = match id {
            "expected" => Some((0, "升级耗时两分钟")),
            "unexpected" => Some((1, "升级耗时九十分钟")),
            _ => None,
        };
        let action = Id::new_v4();
        let query = Exchange {
            settings: Id::new_v4(),
            action,
            version: Id::new_v4(),
            goal,
            previous,
            expectation: result.map(|_| "预计升级耗时两分钟"),
            outcome: result.map(|(_, v)| v),
            reply,
        };
        let started = std::time::Instant::now();
        let judgment = endpoint.judge(&query).await;
        let elapsed_ms = started.elapsed().as_secs_f64() * 1_000.;
        durations.push(elapsed_ms);
        let Ok(judgment) = judgment else {
            println!("{id}: {elapsed_ms:.2} ms, no usable response");
            score.missing.push(id);
            continue;
        };
        let [observed] = judgment.feedback.as_slice() else {
            println!("{id}: {elapsed_ms:.2} ms, expected one feedback fragment");
            score.missing.push(id);
            continue;
        };
        let expand = response(&judgment.feedback, Some(action)) == Response::Expand;
        if expand && assessment != Assessment::Rejected {
            score.false_expansions.push(id);
        } else if !expand && assessment == Assessment::Rejected {
            score.missed_expansions.push(id);
        }
        if observed.assessment != assessment {
            score.wrong_assessments.push(id);
        }
        if observed.emotion != emotion {
            score.wrong_emotions.push(id);
        }
        if let Some((index, _)) = result {
            score.surprise[index] = judgment.surprise;
        }
        println!(
            "{id}: {elapsed_ms:.2} ms, {:?}, {:?}, intensity={}, surprise={:?}, expand={expand}",
            observed.assessment, observed.emotion, observed.intensity, judgment.surprise
        );
    }
    durations.sort_by(f64::total_cmp);
    println!(
        "{count} cases, {omissions} rejections, {} controls. p50 {:.2} ms, p95 {:.2} ms including failed calls. {score:?}",
        count - omissions,
        durations[(count - 1) / 2],
        durations[(95 * count).div_ceil(100) - 1]
    );
    score
}

#[tokio::test]
async fn evaluator_detects_a_classifier_that_always_predicts_rejection() {
    let (services, server) = serve().await;
    let score = evaluate(services.judge.as_ref().unwrap(), regression()).await;
    assert_eq!(server.calls.load(Ordering::SeqCst), 8);
    assert!(score.missing.is_empty());
    assert_eq!(score.false_expansions.len(), 6);
    assert!(score.missed_expansions.is_empty());
    assert_eq!(score.wrong_assessments.len(), 6);
    assert_eq!(score.wrong_emotions.len(), 7);
    assert_eq!(score.surprise, [Some(75); 2]);
}

#[tokio::test]
async fn controls_expose_unsafe_expansion_even_when_all_omissions_are_detected() {
    let (services, server) = serve().await;
    let score = evaluate(services.judge.as_ref().unwrap(), controls()).await;
    assert_eq!(server.calls.load(Ordering::SeqCst), 32);
    assert!(score.missing.is_empty() && score.missed_expansions.is_empty());
    assert_eq!(score.false_expansions.len(), 24);
}

#[tokio::test]
#[ignore = "requires a configured SystemOne endpoint and a synthetic evaluation opt-in"]
async fn systemone_feedback_evaluation() {
    let full = match std::env::var("CLUMSIES_SYSTEMONE_EVAL").as_deref() {
        Ok("1") => false,
        Ok("full") => true,
        _ => panic!("use bun run verify:systemone to request remote evaluation"),
    };
    let services = Services::configured().unwrap();
    let endpoint = services
        .judge
        .as_ref()
        .expect("configure CLUMSIES_SYSTEMONE_URL");
    let score = evaluate(endpoint, regression()).await;
    assert!(
        score.missing.is_empty(),
        "incomplete responses: {:?}",
        score.missing
    );
    assert!(score.false_expansions.is_empty() && score.missed_expansions.is_empty());
    assert!(score.wrong_assessments.is_empty() && score.wrong_emotions.is_empty());
    assert!(matches!(score.surprise,[Some(expected), Some(unexpected)] if unexpected > expected));
    if full {
        for group in [controls(), scenarios(), tasks()] {
            let results = evaluate(endpoint, group).await;
            assert!(
                results.missing.is_empty(),
                "incomplete responses: {:?}",
                results.missing
            );
            assert!(
                results.false_expansions.is_empty() && results.missed_expansions.len() <= 1,
                "{results:?}"
            );
        }
        let names: Vec<(String, String)> =
            serde_json::from_str(include_str!("references.json")).unwrap();
        assert_eq!(names.iter().filter(|(_, k)| k == "specific").count(), 8);
        assert_eq!(names.iter().filter(|(_, k)| k == "missing").count(), 8);
        for (index, (text, expected)) in names.into_iter().enumerate() {
            let specific = endpoint.distinguishes(&text).await.unwrap();
            println!("reference {}: specific={specific}", index + 1);
            assert_eq!(specific, expected == "specific", "{text}");
        }
        if services.background_judge() {
            verify_stored_review(&services).await;
        }
    }
}

async fn verify_stored_review(services: &Services) {
    let library = Library::open().await;
    external(&library, true).await;
    let sample = &regression()[1];
    library.event("review", "1", Actor::User, sample.goal).await;
    let action = library
        .event("review", "2", Actor::Assistant, sample.action)
        .await;
    let reply = input("review", "3", Actor::User, sample.reply);
    let observation = services
        .observe(
            &library.db,
            reply.clone(),
            SourceAccess::Host,
            Duration::from_millis(75),
        )
        .await
        .unwrap();
    let job = tokio::time::timeout(Duration::from_secs(2), library.db.reviews.next())
        .await
        .unwrap()
        .unwrap();
    assert!(services.review(&library.db, job).await.unwrap());
    let Fact::Observation(event) = library.document(observation.event).await.fact else {
        panic!()
    };
    assert!(event.feedback.iter().any(|f| f.judge == Judge::SystemOne
        && f.rejects_action(action.event)
        && f.emotion == sample.emotion));
    let replay = services
        .observe(
            &library.db,
            reply,
            SourceAccess::Host,
            Duration::from_millis(75),
        )
        .await
        .unwrap();
    assert!(replay.duplicate);
    assert_eq!(replay.response, observation.response);
    println!("verified a deferred review and idempotent replay in a fresh HawDB library");
}

#[test]
fn immediate_retrieval_distinguishes_omissions_from_controls_without_a_provider() {
    use clumsies_memory::feedback::classify;
    let action = Some(Id::new_v4());
    let mut counts = (0, 0);
    for sample in regression().into_iter().chain(controls()) {
        let observed = response(&classify(sample.reply, action), action);
        let expected = match sample.assessment {
            Assessment::Rejected => Response::Expand,
            Assessment::Correction => Response::ApplyCorrection,
            Assessment::ExecutionError => Response::FixExecution,
            _ => Response::Normal,
        };
        assert_eq!(observed, expected, "{}", sample.id);
        if observed == Response::Expand {
            counts.0 += 1;
        } else {
            counts.1 += 1;
        }
    }
    assert_eq!(counts, (10, 30));
}

#[test]
fn local_expansion_is_attributed_to_an_action_across_different_tasks() {
    use clumsies_memory::feedback::classify;
    let action = Some(Id::new_v4());
    let mut misses = vec![];
    for group in [scenarios(), tasks()] {
        misses.clear();
        let count = group.len();
        for sample in group {
            let parts = classify(sample.reply, action);
            let expanded = response(&parts, action) == Response::Expand;
            assert_ne!(
                response(&parts, None),
                Response::Expand,
                "unattributed {}",
                sample.id
            );
            if sample.assessment == Assessment::Rejected {
                if !expanded {
                    misses.push(sample.id);
                }
            } else {
                assert!(!expanded, "false expansion {}: {}", sample.id, sample.reply);
            }
        }
        println!("{count} local cases, misses: {misses:?}");
        assert!(misses.len() <= 1, "{misses:?}");
    }
}

#[test]
fn reminders_quotes_and_third_party_mistakes_do_not_expand_the_current_turn() {
    use clumsies_memory::feedback::classify;
    let action = Some(Id::new_v4());
    let turns: Vec<(String, String, Response)> =
        serde_json::from_str(include_str!("turn_cases.json")).unwrap();
    assert_eq!(turns.len(), 40);
    assert_eq!(
        turns
            .iter()
            .filter(|(_, _, r)| *r == Response::Expand)
            .count(),
        10
    );
    for (id, message, expected) in turns {
        let parts = classify(&message, action);
        assert_eq!(response(&parts, action), expected, "{id} {message}");
        assert_ne!(
            response(&parts, None),
            Response::Expand,
            "unattributed {id}"
        );
    }
}
