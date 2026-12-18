//! End-to-end regression for the deterministic pipeline, on synthetic logs.
//! Each expected link is [identity label, exact literal in this message].
use super::*;
use crate::personal::{analysis::Services, store::Fields};
use clumsies_bridge::{
    api::SourceRequest,
    session::{ImportStatus, PAGE_EVENTS},
};
use clumsies_memory::{
    knowledge::{Relation, Revision, Validity},
    record::Fact,
    world::NodeAttribute,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Example {
    id: String,
    session: String,
    text: String,
    #[serde(default)]
    assistant: bool,
    predicate: Option<String>,
    #[serde(default)]
    links: Vec<(String, String)>,
    condition: Option<String>,
    canonical_subject: Option<String>,
    key: Option<String>,
    value: Option<String>,
}

#[derive(Default, Serialize)]
struct Score {
    passed: usize,
    total: usize,
    failures: Vec<String>,
}

#[derive(Default, Serialize)]
struct Report(BTreeMap<&'static str, Score>);

impl Report {
    fn check(&mut self, metric: &'static str, case: &str, correct: bool) {
        let s = self.0.entry(metric).or_default();
        s.total += 1;
        if correct {
            s.passed += 1
        } else {
            s.failures.push(case.into())
        }
    }

    fn print(&self, path: &str) {
        for (name, s) in &self.0 {
            println!(
                "{path} {name}: {}/{} passed, {} errors {:?}",
                s.passed,
                s.total,
                s.total - s.passed,
                s.failures
            );
        }
    }
}

fn events(cases: &[Example]) -> Vec<ObservationInput> {
    let base = crate::personal::now() - 60_000;
    cases
        .iter()
        .enumerate()
        .map(|(i, case)| {
            let actor = if case.assistant {
                Actor::Assistant
            } else {
                Actor::User
            };
            let mut event = input(&case.session, &case.id, actor, &case.text);
            event.occurred_at = Some(base + i as i64 * 1000);
            event
        })
        .collect()
}

async fn load(events: &[ObservationInput], live: bool) -> Library {
    let l = Library::open().await;
    let services = Services::default();
    if live {
        for event in events {
            let r =
                l.db.observe(event.clone(), SourceAccess::Host, None)
                    .await
                    .unwrap();
            assert!(!r.duplicate);
        }
    }
    for replay in [false, true] {
        for page in events.chunks(PAGE_EVENTS) {
            let status = services.import(&l.db, page.to_vec()).await.unwrap();
            assert_eq!(status.len(), page.len());
            for (e, s) in page.iter().zip(status) {
                assert!(
                    if replay || live {
                        matches!(s, ImportStatus::Duplicate)
                    } else {
                        matches!(s, ImportStatus::Added)
                    },
                    "{}",
                    e.source.event
                );
            }
        }
    }
    assert_eq!(
        l.count("SELECT count(*) AS n FROM records WHERE kind='observation'")
            .await,
        events.len() as i64
    );
    l
}

async fn facts(l: &Library) -> BTreeMap<Id, Vec<(Id, Revision)>> {
    l.db.read(|tx| {
        let mut facts = BTreeMap::<Id, Vec<(Id, Revision)>>::new();
        for row in tx.rows(
            "SELECT id FROM records WHERE kind='knowledge' AND deleted=false",
            &[],
        )? {
            let id = row.id("id")?;
            let Fact::Knowledge(k) = store::get(tx, id)?.fact else {
                unreachable!()
            };
            for e in &k.current().evidence {
                if e.relation == Relation::Supports {
                    facts
                        .entry(e.observation)
                        .or_default()
                        .push((id, k.current().clone()));
                }
            }
        }
        Ok(facts)
    })
    .await
    .unwrap()
}

impl Example {
    fn matches(&self, r: &Revision) -> bool {
        let Some(c) = &r.meaning.claim else {
            return false;
        };
        let conditions: Vec<_> = self.condition.iter().map(|v| vec![v.clone()]).collect();
        r.validity == Validity::Active
            && self.predicate.as_ref() == Some(&c.predicate)
            && c.participants.len() == self.links.len()
            && c.participants.iter().enumerate().all(|(i, p)| {
                p.role == if i == 0 { "subject" } else { "object" }
                    && p.entity.name
                        == if i == 0 {
                            self.canonical_subject.as_ref().unwrap_or(&self.links[i].1)
                        } else {
                            &self.links[i].1
                        }
                        .as_str()
            })
            && r.meaning.conditions == conditions
            && match (&c.attribute, self.value.as_ref()) {
                (Some(NodeAttribute::Property { name, value }), Some(v)) => {
                    self.key.as_ref() == Some(name) && value == v
                }
                (Some(NodeAttribute::Label { value }), Some(v)) => value == v,
                (None, Some(v)) => c.participants[0].entity.aliases.contains(v),
                (None, None) => true,
                _ => false,
            }
    }

    async fn traced(&self, l: &Library, event: Id, r: &Revision) -> bool {
        let Some(e) = r.evidence.iter().find(|e| e.observation == event) else {
            return false;
        };
        let page =
            l.db.source(SourceRequest {
                event,
                version: None,
                offset: 0,
            })
            .await
            .unwrap();
        let Some(text) = page.text else { return false };
        text == self.text
            && e.mentions.len() == self.links.len()
            && self.links.iter().enumerate().all(|(i, (_, literal))| {
                e.mentions.iter().any(|m| {
                    m.participant == i
                        && text
                            .chars()
                            .skip(m.start as usize)
                            .take((m.end - m.start) as usize)
                            .eq(literal.chars())
                })
            })
    }
}

struct Link<'a> {
    case: &'a str,
    label: &'a str,
    literal: &'a str,
    node: Option<Id>,
}

fn comparable(literal: &str) -> String {
    clumsies_memory::world::name_key(literal)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn score_links(report: &mut Report, links: &[Link<'_>]) {
    for (n, current) in links.iter().enumerate() {
        // Hold out the first labelled example of each identity as a reference.
        if let Some(reference) = links[..n].iter().find(|p| p.label == current.label) {
            report.check(
                "entity_link",
                current.case,
                current.node.is_some() && reference.node == current.node,
            );
        }
        for prior in &links[..n] {
            let pair = format!("{}+{} ({})", prior.case, current.case, current.label);
            let (Some(a), Some(b)) = (prior.node, current.node) else {
                continue;
            };
            if prior.label == current.label {
                report.check("duplicate_free", &pair, a == b);
            } else if comparable(prior.literal) == comparable(current.literal) {
                report.check("merge_free", &pair, a != b);
            }
        }
    }
}

async fn evaluate(
    l: &Library,
    cases: &[Example],
    inputs: &[ObservationInput],
) -> (Report, Vec<Option<Id>>) {
    let mut report = Report::default();
    let mut graph = facts(l).await;
    let mut links = Vec::new();
    let mut statements = BTreeMap::new();
    for (case, input) in cases.iter().zip(inputs) {
        let event = input.source.id();
        let rows = graph.remove(&event).unwrap_or_default();
        let Some(_) = case.predicate else {
            report.check("no_false_assertion", &case.id, rows.is_empty());
            for _ in &rows {
                report.check("extraction_precision", &case.id, false)
            }
            continue;
        };
        let hit = rows.iter().find(|(_, r)| case.matches(r));
        for row in &rows {
            report.check(
                "extraction_precision",
                &case.id,
                hit.is_some_and(|(id, _)| *id == row.0),
            );
        }
        let metric = if case.links.len() == 2 {
            "directed_relation"
        } else {
            "metadata"
        };
        report.check(metric, &case.id, hit.is_some());
        let traced = match hit {
            Some((id, r)) => {
                statements.insert(case.id.as_str(), *id);
                case.traced(l, event, r).await
            }
            None => false,
        };
        report.check("source", &case.id, traced);
        for (p, (label, literal)) in case.links.iter().enumerate() {
            let node = hit
                .and_then(|(_, r)| r.meaning.claim.as_ref())
                .map(|c| c.participants[p].entity.id());
            links.push(Link {
                case: &case.id,
                label,
                literal,
                node,
            });
        }
    }
    assert!(graph.is_empty(), "found facts outside the labelled input");
    score_links(&mut report, &links);
    for (project, wanted, excluded) in [
        ("Clumsies", "first", "second"),
        ("Glimpse", "second", "first"),
    ] {
        let outcome = world::find(l, world::question(None, &format!("谁维护 {project}？"))).await;
        let contains = |key: &str| {
            outcome
                .hits
                .iter()
                .any(|h| Some(&h.reference.id) == statements.get(key))
        };
        let subject = |key| {
            links
                .iter()
                .find(|link| link.case == key)
                .and_then(|link| link.node)
        };
        let separated =
            matches!((subject(wanted), subject(excluded)), (Some(a), Some(b)) if a != b);
        let correct = separated && contains(wanted) && !contains(excluded);
        println!(
            "{project} corrected recall: {:?}, {} μs (limit {} ms)",
            outcome.record.reason, outcome.record.elapsed_us, outcome.record.allowance.allowance_ms,
        );
        if !correct {
            eprintln!(
                "{project}: expected {:?}, excluded {:?}, separated={separated}, hits={:?}, {:?} after {} μs, stages={:?}",
                statements.get(wanted),
                statements.get(excluded),
                outcome
                    .hits
                    .iter()
                    .map(|h| h.reference.id)
                    .collect::<Vec<_>>(),
                outcome.record.reason,
                outcome.record.elapsed_us,
                outcome.record.stages,
            );
        }
        report.check("corrected_recall", project, correct);
    }
    (report, links.iter().map(|link| link.node).collect())
}

#[tokio::test]
async fn memory_quality() {
    let cases: Vec<Example> = serde_json::from_str(include_str!("quality.json")).unwrap();
    let events = events(&cases);
    let mut results = vec![];
    for (path, live) in [("live", true), ("import", false)] {
        let l = load(&events, live).await;
        let (report, nodes) = evaluate(&l, &cases, &events).await;
        report.print(path);
        results.push((report, nodes));
    }
    assert_eq!(
        results[0].1, results[1].1,
        "live/import identity divergence"
    );
    let (found, adopted, accepted) = super::retrieval::missed_technology().await;
    let mut feedback = Report::default();
    feedback.check("recovered_after_negative", "Tauri", found);
    feedback.check("agent_adopted", "Tauri", adopted);
    feedback.check("user_accepted", "Tauri", accepted);
    feedback.print("feedback");
    for (report, _) in &results {
        for name in [
            "directed_relation",
            "extraction_precision",
            "source",
            "entity_link",
            "metadata",
            "merge_free",
            "duplicate_free",
            "corrected_recall",
            "no_false_assertion",
        ] {
            let s = &report.0[name];
            assert!(
                s.total > 0 && s.passed == s.total,
                "{name} {:?}",
                s.failures
            );
        }
    }
    assert!(found && adopted && accepted);
}
