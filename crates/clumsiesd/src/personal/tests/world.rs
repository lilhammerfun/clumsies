use super::*;
use clumsies_bridge::hosts::{Host, events::from_hook};
use clumsies_memory::{knowledge::Validity, record::Fact};
use serde_json::json;

#[tokio::test]
async fn contrary_rules_in_two_projects_are_independent() {
    let library = Library::open().await;
    let mut rules = Vec::new();
    for (name, message) in [
        ("星河", "以后在这个项目里比较方案，先给我表格。"),
        ("晨光", "以后在这个项目里比较方案，不要用表格。"),
    ] {
        let root = library._dir.path().join(name);
        std::fs::create_dir_all(root.join(".git")).unwrap();
        let mut input = from_hook(
            Host::Codex,
            &json!({
                "hook_event_name":"UserPromptSubmit", "session_id":name,
                "turn_id":"1", "cwd":root, "prompt":message
            }),
        )
        .remove(0);
        input.source.host = "test".into();
        let receipt = library
            .db
            .observe(input, SourceAccess::Host, None)
            .await
            .unwrap();
        assert_eq!(
            receipt.affected.len(),
            1,
            "{name} must not revoke another project's rule"
        );
        rules.push(receipt.affected[0]);
    }
    assert_ne!(rules[0], rules[1]);
    for id in rules {
        let Fact::Knowledge(k) = library.document(id).await.fact else {
            panic!()
        };
        assert_eq!(k.current().validity, Validity::Active);
    }
}

use crate::personal::index::Index;
use clumsies_memory::{
    recall::{Outcome, Representation, Request},
    world::{Entity, ProjectScope},
};
use std::time::Instant;

async fn say(l: &Library, p: &str, q: &str) -> Receipt {
    let mut event = input(&Id::new_v4().to_string(), "p", Actor::User, q);
    event.project = Some(Entity::project(p));
    l.db.observe(event, SourceAccess::Host, None).await.unwrap()
}
pub(super) fn question(p: Option<&str>, q: &str) -> Request {
    Request {
        session: Id::new_v4().to_string(),
        host: "test".into(),
        request_id: "search".into(),
        project: p.map(Entity::project),
        query: q.into(),
        response_to: None,
        goal: None,
        historical: false,
        quote: false,
        target: None,
        exclude: vec![],
        as_of: None,
        known_at: None,
    }
}
pub(super) async fn find(l: &Library, r: Request) -> Outcome {
    let index = Index::new(l.db.clone(), l._dir.path().join("unused"));
    let prefs = l.db.settings().await.unwrap();
    l.db.recall(&index, r, prefs, Instant::now()).await.unwrap()
}
fn facts(out: &Outcome) -> Vec<Id> {
    out.hits
        .iter()
        .filter(|h| h.reference.form == Representation::Knowledge)
        .map(|h| h.reference.id)
        .collect()
}

#[tokio::test]
async fn project_checks_precede_early_exit_and_cover_replay_and_summary() {
    let l = Library::open().await;
    let a = say(&l, "星河", "以后在这个项目里比较方案，先给我表格。")
        .await
        .affected[0];
    let b = say(&l, "晨光", "以后在这个项目里比较方案，不要用表格。")
        .await
        .affected[0];
    for (project, id) in [("星河", a), ("晨光", b)] {
        let req = question(Some(project), "请比较两个数据库");
        let out = find(&l, req.clone()).await;
        assert_eq!(facts(&out), [id], "{out:?}");
        assert!(out.record.stages.iter().any(|s| s.name == "entities"));
        assert_eq!(find(&l, req).await.hits, out.hits);
    }
    let unrelated = find(&l, question(Some("远山"), "比较方案时是否需要表格")).await;
    assert!(unrelated.hits.is_empty(), "{unrelated:?}");
    let no_place = find(&l, question(None, "比较方案先给表格")).await;
    assert!(no_place.hits.is_empty(), "{no_place:?}");
}

#[tokio::test]
async fn where_it_was_said_does_not_choose_what_it_applies_to() {
    let l = Library::open().await;
    let receipt = say(&l, "星河", "以后在晨光项目里比较方案，不要用表格。").await;
    let Fact::Observation(o) = l.document(receipt.event).await.fact else {
        panic!()
    };
    assert_eq!(o.observed_in.unwrap().name, "星河");
    assert!(
        o.mentions.iter().any(|p| p.name == "晨光"),
        "{:?}",
        o.mentions
    );
    let Fact::Knowledge(k) = l.document(receipt.affected[0]).await.fact else {
        panic!()
    };
    assert_eq!(
        k.current().meaning.claim.as_ref().unwrap().application,
        ProjectScope::Projects {
            projects: vec![Entity::introduced("project", "晨光", receipt.event)]
        }
    );
    let from_a = find(&l, question(Some("星河"), "比较三个方案")).await;
    assert!(from_a.hits.is_empty(), "{from_a:?}");
    for (project, q) in [("晨光", "比较三个方案"), ("星河", "比较晨光项目的两个方案")]
    {
        let out = find(&l, question(Some(project), q)).await;
        assert_eq!(facts(&out), receipt.affected, "{out:?}");
    }
}

#[tokio::test]
async fn an_unqualified_preference_does_not_mean_all_projects() {
    let l = Library::open().await;
    let r = say(&l, "星河", "我喜欢先看对比表").await;
    let Fact::Knowledge(k) = l.document(r.affected[0]).await.fact else {
        panic!()
    };
    assert!(matches!(
        k.current().meaning.claim.as_ref().unwrap().application,
        ProjectScope::Unspecified { .. }
    ));
    let local = find(&l, question(Some("星河"), "比较两个方案")).await;
    assert_eq!(facts(&local), r.affected);
    let out = find(&l, question(Some("晨光"), "对比表比较方案")).await;
    assert!(out.hits.is_empty(), "{out:?}");
    let global = say(&l, "星河", "以后在所有项目里比较方案，先给我表格。").await;
    let out = find(&l, question(Some("晨光"), "比较两个方案")).await;
    assert_eq!(facts(&out), global.affected, "{out:?}");
}

#[tokio::test]
async fn specific_rule_overrides_the_global_default_without_erasing_it() {
    let l = Library::open().await;
    let global = say(&l, "甲", "以后在所有项目里比较方案，先给我表格。")
        .await
        .affected[0];
    let local = say(&l, "星河", "以后在这个项目里比较方案，不要用表格。")
        .await
        .affected[0];
    let out = find(&l, question(Some("星河"), "比较两种存储方案")).await;
    assert_eq!(facts(&out), [local], "{out:?}");
    let other = find(&l, question(Some("乙"), "比较两种存储方案")).await;
    assert_eq!(facts(&other), [global], "{other:?}");
    let withdrawn = say(&l, "星河", "取消之前的要求：比较方案不用表格。").await;
    assert_eq!(withdrawn.affected, [local]);
    let out = find(&l, question(Some("星河"), "比较两种存储方案")).await;
    assert_eq!(facts(&out), [global], "{out:?}");
}

#[tokio::test]
async fn graph_distinguishes_additive_relations_subjects_and_aliases() {
    let l = Library::open().await;
    let alias = say(&l, "星河", "这个项目也叫银河").await;
    assert_eq!(alias.affected.len(), 1);
    let rule = say(&l, "星河", "以后在这个项目里比较方案，先给我表格。")
        .await
        .affected[0];
    let uses = say(&l, "星河", "星河使用 HawDB 存储个人记忆。星河使用 Tauri。").await;
    assert_eq!(uses.affected.len(), 2);
    let author = say(&l, "星河", "王伟开发星河。").await;
    assert_eq!(author.affected.len(), 1);
    let out = find(&l, question(Some("晨光"), "请比较银河的两种方案")).await;
    assert!(facts(&out).contains(&rule), "{out:?}");
    let out = find(&l, question(Some("晨光"), "王伟开发了哪些项目？")).await;
    assert!(facts(&out).contains(&author.affected[0]), "{out:?}");
    assert!(!facts(&out).contains(&rule));
    let out = find(&l, question(Some("晨光"), "星河的技术栈是什么？")).await;
    for id in &uses.affected {
        assert!(facts(&out).contains(id), "{out:?}");
    }
    let project = Entity::project("星河").id();
    let incoming =
        l.db.read(move |tx| store::incoming(tx, project, &["entity:applies_to"]))
            .await
            .unwrap();
    assert!(incoming.contains(&rule));
    assert!(incoming.contains(&author.affected[0]));
    l.db.delete(alias.experience, l.document(alias.experience).await.version)
        .await
        .unwrap();
    let out = find(&l, question(Some("晨光"), "请比较银河的两种方案")).await;
    assert!(!facts(&out).contains(&rule), "{out:?}");
}

#[tokio::test]
async fn same_display_name_does_not_merge_distinct_repositories() {
    let l = Library::open().await;
    let mut ids = Vec::new();
    let mut places = Vec::new();
    for name in ["team-one", "team-two"] {
        let mut p = Entity::project("demo");
        p.identity = Some(clumsies_memory::stable_id("origin", &[name]));
        let mut note = input(
            name,
            "write",
            Actor::User,
            "以后在这个项目里比较方案，先给我表格",
        );
        note.project = Some(p.clone());
        ids.push(
            l.db.observe(note, SourceAccess::Host, None)
                .await
                .unwrap()
                .affected[0],
        );
        places.push(p);
    }
    assert_ne!(ids[0], ids[1]);
    for (place, id) in places.into_iter().zip(ids) {
        let mut req = question(None, "比较两种方案");
        req.project = Some(place);
        let out = find(&l, req).await;
        assert_eq!(facts(&out), [id], "{out:?}");
    }
    let unknown = find(&l, question(None, "比较 demo 项目的两个方案")).await;
    assert!(unknown.hits.is_empty(), "{unknown:?}");
    assert!(unknown.missing.iter().any(|s| s.contains("项目")));
}

async fn imported(l: &Library, at: i64, line: &str) -> Receipt {
    let mut event = input("old", &at.to_string(), Actor::User, line);
    event.project = Some(Entity::project("星河"));
    event.occurred_at = Some(at);
    l.db.observe(event, SourceAccess::Import, None)
        .await
        .unwrap()
}

#[tokio::test]
async fn two_clocks_and_late_imports_preserve_the_historical_answer() {
    for late in [false, true] {
        let l = Library::open().await;
        let earlier = "星河的数据库是 SQLite";
        let later = "星河的数据库是 HawDB";
        let (one, two) = if late {
            ((4000, later), (1000, earlier))
        } else {
            ((1000, earlier), (4000, later))
        };
        let first = imported(&l, one.0, one.1).await;
        let recorded = l.document(first.affected[0]).await.changed_at;
        let _second = imported(&l, two.0, two.1).await;
        let current = find(&l, question(Some("星河"), "数据库是什么？")).await;
        assert_eq!(facts(&current).len(), 1, "{current:?}");
        assert!(
            current.hits.iter().any(|h| h.text.contains("HawDB")),
            "{current:?}"
        );
        let mut req = question(Some("星河"), "数据库是什么？");
        req.as_of = Some(2000);
        let past = find(&l, req.clone()).await;
        assert_eq!(facts(&past).len(), 1, "{past:?}");
        let hit = &past.hits[0];
        assert!(hit.historical && hit.text.contains("SQLite"), "{hit:?}");
        let time = hit.period.unwrap();
        assert_eq!(time.valid_at, 1000);
        assert_eq!(time.invalid_at, Some(4000));
        assert!(time.expired_at.unwrap() >= time.recorded_at);
        req.request_id = "interval-end".into();
        req.as_of = Some(4000);
        let boundary = find(&l, req.clone()).await;
        assert_eq!(facts(&boundary), facts(&current));
        req.request_id = "prior-knowledge".into();
        req.known_at = Some(recorded);
        let at_the_time = find(&l, req).await;
        assert_eq!(facts(&at_the_time), first.affected, "{at_the_time:?}");
        assert!(at_the_time.hits[0].period.unwrap().invalid_at.is_none());
    }
}

#[tokio::test]
async fn a_second_hop_requires_a_verified_fact_and_never_grants_an_instruction() {
    let l = Library::open().await;
    let author = say(&l, "星河", "王伟开发星河。").await;
    let database = say(&l, "星河", "星河的数据库是 HawDB。").await.affected[0];
    say(&l, "星河", "以后在这个项目里比较方案，先给我表格。").await;
    say(&l, "晨光", "晨光的数据库是 SQLite。").await;
    let request = question(Some("晨光"), "王伟开发的项目用了什么数据库？");
    let answer = find(&l, request.clone()).await;
    let ids = facts(&answer);
    assert_eq!(ids.len(), 2, "{answer:?}");
    assert!(
        ids.contains(&author.affected[0]) && ids.contains(&database),
        "{answer:?}"
    );
    assert!(answer.record.stages.iter().any(|s| s.name == "relations"));
    let via = answer
        .hits
        .iter()
        .find(|h| h.reference.id == database)
        .unwrap()
        .via
        .unwrap();
    assert_eq!(via.id, author.affected[0]);
    assert_eq!(answer.hits, find(&l, request.clone()).await.hits);
    l.db.delete(
        author.experience,
        l.document(author.experience).await.version,
    )
    .await
    .unwrap();
    assert!(
        find(&l, request).await.hits.is_empty(),
        "an erased path cannot be replayed"
    );
}

#[tokio::test]
async fn a_historical_path_resolves_every_hop_at_the_same_two_clocks() {
    use clumsies_memory::knowledge::Change;
    let l = Library::open().await;
    let work = imported(&l, 1000, "王伟开发星河。").await;
    let storage = imported(&l, 1100, "星河的数据库是 HawDB。").await;
    let dawn = imported(&l, 1200, "晨光的数据库是 DuckDB。").await;
    let cutoff = l.document(dawn.affected[0]).await.changed_at;
    let replacement = imported(&l, 4000, "星河的数据库是 SQLite。").await;
    let author = l.document(work.affected[0]).await;
    let Fact::Knowledge(k) = author.fact else {
        panic!()
    };
    let mut correction = k.current().meaning.clone();
    correction.statement = "王伟开发晨光".into();
    l.db.change(
        author.id,
        author.version,
        Change::Correct {
            meaning: Box::new(correction),
        },
    )
    .await
    .unwrap();

    let query = || question(Some("别处"), "王伟开发的项目用了什么数据库？");
    let current = find(&l, query()).await;
    assert!(facts(&current).contains(&dawn.affected[0]), "{current:?}");
    for (at, known_at, expected) in [
        (1050, None, None),
        (1100, None, Some("HawDB")),
        (4000, Some(cutoff), Some("HawDB")),
        (4000, None, Some("SQLite")),
    ] {
        let mut request = query();
        request.as_of = Some(at);
        request.known_at = known_at;
        let then = find(&l, request.clone()).await;
        assert!(facts(&then).contains(&author.id), "{then:?}");
        assert!(!facts(&then).contains(&dawn.affected[0]), "{then:?}");
        let linked: Vec<_> = then.hits.iter().filter(|h| h.via.is_some()).collect();
        assert_eq!(linked.len(), usize::from(expected.is_some()), "{then:?}");
        if let Some(name) = expected {
            let h = linked[0];
            assert!(h.historical && h.text.contains(name), "{then:?}");
            assert_eq!(h.via.unwrap().id, author.id);
            assert!(
                replacement.affected.contains(&h.reference.id)
                    || storage.affected.contains(&h.reference.id)
            );
        }
        assert_eq!(then.hits, find(&l, request).await.hits);
    }
}

#[tokio::test]
async fn negation_only_invalidates_the_named_object_and_history_cites_only_known_sources() {
    let l = Library::open().await;
    let start = imported(&l, 1000, "星河使用 HawDB。星河使用 Tauri。").await;
    let before = l.document(start.affected[0]).await.changed_at;
    let repeat = imported(&l, 1200, "星河使用 HawDB。").await;
    assert_eq!(repeat.affected, [start.affected[0]]);
    let stop = imported(&l, 1800, "星河不再使用 HawDB。").await;
    assert_eq!(stop.affected.len(), 2);
    let active = find(&l, question(Some("星河"), "星河的技术栈是什么？")).await;
    assert!(!facts(&active).contains(&start.affected[0]), "{active:?}");
    assert!(facts(&active).contains(&start.affected[1]));
    assert!(active.hits.iter().any(|h| h.text.contains("不再使用")));
    let mut past = question(Some("星河"), "星河的技术栈是什么？");
    past.as_of = Some(1500);
    past.known_at = Some(before);
    let then = find(&l, past).await;
    let first = then
        .hits
        .iter()
        .find(|h| h.reference.id == start.affected[0])
        .unwrap();
    assert_eq!(first.sources, [start.event]);
    assert_eq!(first.validity, Some(Validity::Active));
    assert!(first.period.unwrap().invalid_at.is_none());
}

#[tokio::test]
async fn missing_project_and_quoted_or_hypothetical_declarations_never_become_defaults() {
    let l = Library::open().await;
    for line in [
        "如果星河使用 HawDB，就试试。",
        "“星河使用 HawDB。”",
        "星河使用 HawDB 吗？",
        "假设在所有项目中我喜欢比较表格",
        "并非所有项目以后都要表格",
        "这次不用表格",
    ] {
        let event = say(&l, "星河", line).await;
        assert!(event.affected.is_empty(), "{line}");
    }
    let pending = l
        .event(
            "s",
            "1",
            Actor::User,
            "以后在这个项目里比较方案，先给我表格。",
        )
        .await;
    let Fact::Knowledge(k) = l.document(pending.affected[0]).await.fact else {
        panic!()
    };
    assert_eq!(k.current().validity, Validity::NeedsClarification);
    assert!(matches!(
        &k.current().meaning.claim.as_ref().unwrap().application,
        ProjectScope::Unresolved { .. }
    ));
    for location in [None, Some("星河"), Some("晨光")] {
        let r = find(&l, question(location, "比较方案先给我表格")).await;
        assert!(!facts(&r).contains(&pending.affected[0]), "{r:?}");
    }
}

#[tokio::test]
async fn an_example_is_a_mention_not_a_target_and_learn_cannot_invent_or_pool_scopes() {
    use clumsies_bridge::api::Proposal;
    use clumsies_memory::{formation, knowledge::Relation};

    let l = Library::open().await;
    let example = say(&l, "星河", "以后比较方案，拿晨光项目作例子，先给我表格。").await;
    let Fact::Observation(event) = l.document(example.event).await.fact else {
        panic!()
    };
    assert!(
        event.mentions.iter().any(|e| e.name == "晨光"),
        "{:?}",
        event.mentions
    );
    let Fact::Knowledge(k) = l.document(example.affected[0]).await.fact else {
        panic!()
    };
    assert!(
        matches!(&k.current().meaning.claim.as_ref().unwrap().application,
        ProjectScope::Unspecified{observed_in:Some(p)} if p.name=="星河")
    );
    let a = say(&l, "星河", "讨论接口的长期稳定性").await;
    let b = say(&l, "晨光", "讨论接口的长期稳定性").await;
    let meaning = formation::from_user("我偏好接口稳定性").remove(0).meaning;
    let proposal = |sources: Vec<Id>| Proposal {
        sources,
        meaning: meaning.clone(),
        principle: false,
        relation: Relation::Supports,
        qualification: None,
        existing: None,
        version: None,
    };
    assert!(matches!(
        l.db.learn("test", proposal(vec![a.event, b.event])).await,
        Err(Error::Denied)
    ));
    let mut fabricated = proposal(vec![a.event]);
    fabricated.meaning.claim = k.current().meaning.claim.clone();
    fabricated.meaning.claim.as_mut().unwrap().application = ProjectScope::AllProjects;
    assert!(matches!(
        l.db.learn("test", fabricated).await,
        Err(Error::Denied)
    ));
    let id = l.db.learn("test", proposal(vec![a.event])).await.unwrap();
    let mut challenge = proposal(vec![b.event]);
    challenge.relation = Relation::Contradicts;
    challenge.existing = Some(id);
    challenge.version = Some(l.document(id).await.version);
    assert!(matches!(
        l.db.learn("test", challenge).await,
        Err(Error::Denied)
    ));
    let declared = say(&l, "星河", "在晨光项目里核对接口的长期稳定性。").await;
    let other =
        l.db.learn("test", proposal(vec![declared.event]))
            .await
            .unwrap();
    let Fact::Knowledge(k) = l.document(other).await.fact else {
        panic!()
    };
    assert!(
        matches!(&k.current().meaning.claim.as_ref().unwrap().application,
        ProjectScope::Projects{projects} if projects[0].name=="晨光")
    );
    assert_ne!(other, id);
}

#[tokio::test]
async fn an_illustrative_project_supplies_facts_without_choosing_the_instruction() {
    let l = Library::open().await;
    let local = say(&l, "晨光", "以后在这个项目里比较方案，不要用表格。").await;
    let remote = say(&l, "星河", "以后在这个项目里比较方案，先给我表格。").await;
    let storage = say(&l, "星河", "星河的数据库是 HawDB。").await;
    for query in [
        "比较两个方案，拿星河项目的数据库作例子。",
        "以星河为例，比较两个数据库方案。",
        "Compare two database options using 星河 as an example.",
    ] {
        let req = question(Some("晨光"), query);
        let out = find(&l, req.clone()).await;
        let offered = facts(&out);
        assert!(!offered.contains(&remote.affected[0]), "{query} {out:?}");
        assert!(offered.contains(&local.affected[0]), "{query} {out:?}");
        assert!(offered.contains(&storage.affected[0]), "{query} {out:?}");
        assert_eq!(find(&l, req).await.hits, out.hits);
    }
    let target = find(&l, question(Some("晨光"), "请比较星河项目的两个方案")).await;
    assert_eq!(facts(&target), remote.affected, "{target:?}");
}

#[tokio::test]
async fn removing_the_last_source_cleans_up_shared_entity_names_and_native_edges() {
    let l = Library::open().await;
    let a = say(&l, "甲", "星河使用 HawDB。").await;
    let b = say(&l, "乙", "晨光使用 HawDB。").await;
    let id = l.node("HawDB").await;
    let refs = |db: Store| async move {
        db.read(move |tx| store::incoming(tx, id, &["entity:object"]))
            .await
            .unwrap()
    };
    assert_eq!(refs(l.db.clone()).await.len(), 2);
    l.db.delete(a.experience, l.document(a.experience).await.version)
        .await
        .unwrap();
    assert_eq!(refs(l.db.clone()).await, b.affected);
    l.db.delete(b.experience, l.document(b.experience).await.version)
        .await
        .unwrap();
    assert!(refs(l.db.clone()).await.is_empty());
    assert_eq!(l.count("SELECT count(*) AS n FROM entity_names").await, 0);
    assert_eq!(
        l.count("SELECT count(*) AS n FROM interpretations").await,
        0
    );
    assert_eq!(
        l.count("SELECT count(*) AS n FROM former_participants")
            .await,
        0
    );
}

#[tokio::test]
async fn local_scope_resolution_is_not_limited_to_recent_global_or_other_project_statements() {
    let l = Library::open().await;
    let local = say(&l, "星河", "以后在这个项目里比较方案，先给我表格。").await;
    let global = say(&l, "晨光", "以后在所有项目里比较方案，不要用表格。").await;
    for i in 0..34 {
        say(
            &l,
            &format!("团队{i}"),
            "以后在这个项目里比较方案，先给我表格。",
        )
        .await;
    }
    for (place, expected) in [("星河", local.affected), ("新工作区", global.affected)] {
        let out = find(&l, question(Some(place), "请对比两个方案")).await;
        assert_eq!(facts(&out), expected, "{out:?}");
        assert!(out.record.examined.len() <= 4, "{:?}", out.record);
    }
}

#[tokio::test]
async fn owner_can_traverse_a_project_correct_its_storage_and_resolve_a_reference() {
    use clumsies_bridge::library::{Collection, Query};
    use clumsies_memory::knowledge::Change;
    let l = Library::open().await;
    let uses = say(&l, "星河", "星河的数据库是 SQLite。").await.affected[0];
    let person = say(&l, "星河", "王伟开发星河。").await.affected[0];
    say(&l, "星河", "这个项目也叫银河。").await;
    let detail = l.db.detail(uses, 0).await.unwrap();
    assert!(
        detail
            .connections
            .iter()
            .any(|n| n.entity.name == "星河" && n.item.id == person)
    );
    assert!(detail.projects.iter().any(|p| p.name == "星河"));
    let result =
        l.db.query(Query {
            collection: Collection::Search,
            text: "银河".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(result.items.iter().any(|item| item.id == uses));
    assert!(
        l.db.query(Query {
            collection: Collection::Portrait,
            ..Default::default()
        })
        .await
        .unwrap()
        .items
        .is_empty()
    );
    let Fact::Knowledge(k) = detail.document.fact else {
        panic!()
    };
    let mut meaning = k.current().meaning.clone();
    meaning.statement = "星河的数据库是 HawDB".into();
    l.db.change(
        uses,
        detail.document.version,
        Change::Correct {
            meaning: Box::new(meaning),
        },
    )
    .await
    .unwrap();
    let Fact::Knowledge(k) = l.document(uses).await.fact else {
        panic!()
    };
    assert!(
        k.current()
            .meaning
            .claim
            .as_ref()
            .unwrap()
            .index_text()
            .contains("HawDB")
    );
    assert!(
        !k.current()
            .meaning
            .claim
            .as_ref()
            .unwrap()
            .index_text()
            .contains("SQLite")
    );
    assert!(
        k.history()[0]
            .meaning
            .claim
            .as_ref()
            .unwrap()
            .index_text()
            .contains("SQLite")
    );
    let pending = l
        .event("x", "p", Actor::User, "以后在这个项目比较方案先给我表格。")
        .await
        .affected[0];
    let doc = l.document(pending).await;
    let Fact::Knowledge(k) = doc.fact else {
        panic!()
    };
    let mut meaning = k.current().meaning.clone();
    meaning.claim.as_mut().unwrap().application = ProjectScope::Projects {
        projects: vec![Entity::project("星河")],
    };
    l.db.change(
        pending,
        doc.version,
        Change::Correct {
            meaning: Box::new(meaning),
        },
    )
    .await
    .unwrap();
    let out = find(&l, question(Some("星河"), "比较两个方案")).await;
    assert!(facts(&out).contains(&pending), "{out:?}");
    let out = find(&l, question(Some("晨光"), "比较两个方案")).await;
    assert!(!facts(&out).contains(&pending), "{out:?}");
}

#[tokio::test]
async fn a_project_name_locates_facts_but_does_not_make_every_fact_relevant() {
    let l = Library::open().await;
    let rule = say(&l, "星河", "以后在这个项目里比较方案，先给我表格。")
        .await
        .affected[0];
    let data = say(
        &l,
        "星河",
        "王伟开发星河。星河的数据库是 HawDB。星河使用 Tauri。",
    )
    .await;
    assert_eq!(data.affected.len(), 3);
    for query in ["请比较星河项目的两个方案", "请比较星河的两个方案"] {
        let out = find(&l, question(Some("晨光"), query)).await;
        assert_eq!(facts(&out), [rule], "{out:?}");
    }
    let report = find(&l, question(Some("星河"), "帮我写星河项目的周报")).await;
    assert!(report.hits.is_empty(), "{report:?}");
    let database = find(&l, question(Some("晨光"), "星河项目的数据库是什么？")).await;
    assert_eq!(facts(&database), [data.affected[1]], "{database:?}");
    let summary = find(&l, question(Some("晨光"), "请介绍星河项目的情况")).await;
    assert_eq!(facts(&summary).len(), 3, "{summary:?}");
}

#[tokio::test]
async fn two_compatible_instructions_can_choose_the_more_informative_one() {
    let l = Library::open().await;
    let broad = say(&l, "星河", "以后在这个项目里比较方案，用表格。")
        .await
        .affected[0];
    let specific = say(&l, "星河", "以后在这个项目里比较方案，先给我表格。")
        .await
        .affected[0];
    assert_ne!(broad, specific);
    let out = find(&l, question(Some("星河"), "请比较两个方案")).await;
    assert_eq!(facts(&out), [specific], "{out:?}");
    assert!(out.missing.is_empty(), "{out:?}");
}

#[tokio::test]
async fn concurrent_exclusive_claims_are_reported_without_offering_either_version() {
    let l = Library::open().await;
    let a = say(&l, "星河", "星河的数据库是 SQLite。").await.affected[0];
    let earlier = l.document(a).await;
    let b = say(&l, "星河", "星河的数据库是 HawDB。").await;
    assert_eq!(b.affected.len(), 2);
    // Both devices had supported statements before either device saw the other.
    l.db.write(move |tx| store::put(tx, &earlier))
        .await
        .unwrap();
    let out = find(&l, question(Some("星河"), "星河的数据库是什么？")).await;
    assert!(out.hits.is_empty(), "{out:?}");
    assert!(out.missing.iter().any(|s| s.contains("冲突")), "{out:?}");
}

#[tokio::test]
async fn out_of_order_imports_split_intervals_without_rewriting_what_was_known() {
    for order in [
        [4000, 1000, 2500],
        [1000, 4000, 2500],
        [2500, 4000, 1000],
        [4000, 2500, 1000],
    ] {
        let l = Library::open().await;
        let phrase = |at| match at {
            1000 => "星河的数据库是 SQLite",
            2500 => "星河的数据库是 DuckDB",
            _ => "星河的数据库是 HawDB",
        };
        let mut last_recorded = 0;
        for (i, t) in order.into_iter().enumerate() {
            let receipt = imported(&l, t, phrase(t)).await;
            if i == 1 {
                last_recorded = l.document(receipt.event).await.changed_at;
                tokio::time::sleep(std::time::Duration::from_millis(3)).await;
            }
        }
        let lookup = |at, cutoff| {
            let mut r = question(Some("星河"), "数据库是什么？");
            r.as_of = Some(at);
            r.known_at = cutoff;
            r
        };
        for (at, start, end) in [
            (2000, 1000, Some(2500)),
            (2500, 2500, Some(4000)),
            (4000, 4000, None),
        ] {
            let result = find(&l, lookup(at, None)).await;
            assert_eq!(facts(&result).len(), 1, "{order:?} {result:?}");
            assert_eq!(result.hits[0].text, phrase(start), "{order:?}");
            let period = result.hits[0].period.unwrap();
            assert_eq!(
                (period.valid_at, period.invalid_at),
                (start, end),
                "{order:?}"
            );
        }
        if order[2] == 2500 {
            let then = find(&l, lookup(3000, Some(last_recorded))).await;
            assert_eq!(facts(&then).len(), 1, "{order:?} {then:?}");
            assert_eq!(then.hits[0].text, phrase(1000));
            assert_eq!(then.hits[0].period.unwrap().invalid_at, Some(4000));
        }
    }
}

#[tokio::test]
async fn project_qualifiers_do_not_turn_the_comparison_subject_into_a_global_rule() {
    let l = Library::open().await;
    for (line, expected) in [
        ("以后在星河这个项目里比较方案，先给我表格。", vec!["星河"]),
        (
            "以后在星河和晨光项目里比较方案，先给我表格。",
            vec!["星河", "晨光"],
        ),
        (
            "以后在星河项目和晨光项目里比较方案，先给我表格。",
            vec!["星河", "晨光"],
        ),
        ("以后比较所有项目的方案，先给我表格。", vec![]),
    ] {
        let owned = line.to_owned();
        let parsed =
            l.db.read(move |tx| {
                let place = Entity::project("别处");
                let catalog = super::super::world::Catalog::load(tx, &owned, Some(&place))?;
                Ok(catalog.understand(&owned, Some(&place)))
            })
            .await
            .unwrap();
        assert_eq!(parsed.len(), 1, "{line} {parsed:?}");
        let m = &parsed[0].meaning;
        let scope = &m.claim.as_ref().unwrap().application;
        if expected.is_empty() {
            assert!(
                matches!(scope, ProjectScope::Unspecified { .. }),
                "{line} {scope:?}"
            );
        } else {
            assert!(
                matches!(scope, ProjectScope::Projects { .. }),
                "{line} {scope:?}"
            );
            let mut names = scope
                .projects()
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>();
            names.sort();
            assert_eq!(names, expected, "{line}");
        }
        assert_eq!(m.scope, "比较方案", "{line} {m:?}");
    }
}

#[tokio::test]
async fn statements_have_independent_objects_and_keep_the_speaker_of_an_assessment() {
    let l = Library::open().await;
    let list = say(&l, "晨光", "王伟开发星河项目。星河使用 HawDB 和 Tauri。").await;
    assert_eq!(list.affected.len(), 3);
    let Fact::Observation(o) = l.document(list.event).await.fact else {
        panic!()
    };
    assert!(
        !o.mentions.iter().any(|e| e.name.contains("开发")),
        "{:?}",
        o.mentions
    );
    say(&l, "晨光", "星河不再使用 HawDB。").await;
    let stack = find(&l, question(Some("晨光"), "星河项目的技术栈是什么？")).await;
    assert!(
        stack
            .hits
            .iter()
            .any(|h| h.text.contains("Tauri") && !h.text.contains("HawDB"))
    );
    assert!(!stack.hits.iter().any(|h| h.text.contains("星河使用 HawDB")));
    let decisions = say(
        &l,
        "晨光",
        "2026年12月，王伟决定重构星河。王伟认为原来的 macOS 方案维护成本过高。",
    )
    .await;
    assert_eq!(decisions.affected.len(), 2);
    let claims = async |id| {
        let Fact::Knowledge(k) = l.document(id).await.fact else {
            panic!()
        };
        k.current().meaning.claim.clone().unwrap()
    };
    let decision = claims(decisions.affected[0]).await;
    assert_eq!(decision.predicate, "decided");
    let participant = |role: &str, kind: &str, name: &str| {
        decision
            .participants
            .iter()
            .any(|p| p.role == role && p.entity.kind == kind && p.entity.name == name)
    };
    assert!(participant("subject", "person", "王伟"));
    assert!(participant("object", "project", "星河"));
    assert!(participant("action", "activity", "重构"));
    assert!(participant("time", "date", "2026年12月"));
    let assessment = claims(decisions.affected[1]).await;
    assert!(!assessment.is_instruction());
    assert_eq!(assessment.predicate, "assesses");
    assert_eq!(
        assessment.participants[0].entity,
        Entity::introduced("person", "王伟", list.event)
    );
    assert!(
        assessment.participants[1]
            .entity
            .name
            .contains("维护成本过高")
    );
    let query = find(&l, question(Some("晨光"), "星河项目决定了什么？")).await;
    assert!(facts(&query).contains(&decisions.affected[0]), "{query:?}");
    assert!(!facts(&query).contains(&decisions.affected[1]));
}

#[tokio::test]
async fn cooccurring_person_project_and_technologies_are_distinct_grounded_facts() {
    let l = Library::open().await;
    let delivery = say(
        &l,
        "RuleCabinet",
        "王伟开发 Clumsies，Clumsies 使用 Tauri，Clumsies 使用 HawDB 存储个人记忆。",
    )
    .await;
    assert_eq!(delivery.affected.len(), 3, "{delivery:?}");
    let query = question(Some("RuleCabinet"), "王伟开发的项目用了什么技术栈？");
    let out = find(&l, query).await;
    assert_eq!(facts(&out).len(), 3, "{out:?}");
    let tech: Vec<_> = out.hits.iter().filter(|h| h.via.is_some()).collect();
    assert_eq!(tech.len(), 2);
    assert!(
        tech.iter()
            .all(|h| h.sources == [delivery.event] && h.via.unwrap().id == delivery.affected[0])
    );
    assert!(tech.iter().any(|h| {
        h.claim
            .as_ref()
            .unwrap()
            .participants
            .iter()
            .any(|p| p.role == "purpose" && p.entity.name == "存储个人记忆")
    }));
    let quoted = say(
        &l,
        "RuleCabinet",
        "王伟认为星河使用 Tauri，晨光使用 HawDB。",
    )
    .await;
    assert!(quoted.affected.is_empty());
}

#[tokio::test]
async fn a_path_follows_the_requested_role_including_the_owners_projects() {
    let l = Library::open().await;
    let work = say(&l, "本地", "王伟开发星河。王伟维护晨光。我开发远山。").await;
    let storage = say(
        &l,
        "本地",
        "星河的数据库是 HawDB。晨光的数据库是 SQLite。远山的数据库是 DuckDB。",
    )
    .await;
    assert_eq!((work.affected.len(), storage.affected.len()), (3, 3));
    for (query, i) in [
        ("王伟开发的项目用了什么数据库？", 0),
        ("王伟维护的项目用了什么数据库？", 1),
        ("我开发的项目用了什么数据库？", 2),
    ] {
        let out = find(&l, question(Some("别处"), query)).await;
        let ids = facts(&out);
        assert_eq!(ids.len(), 2, "{query} {out:?}");
        assert!(
            ids.contains(&work.affected[i]) && ids.contains(&storage.affected[i]),
            "{query} {out:?}"
        );
        assert!(
            out.hits
                .iter()
                .any(|h| h.reference.id == storage.affected[i]
                    && h.via.is_some_and(|v| v.id == work.affected[i]))
        );
    }
}

#[tokio::test]
async fn a_project_fact_is_not_displaced_by_an_unrelated_recent_window() {
    let l = Library::open().await;
    let database = say(&l, "星河", "星河的数据库是 HawDB。").await.affected[0];
    for batch in 0..12 {
        let list = (batch * 6..batch * 6 + 6)
            .map(|i| format!("星河使用 Toolkit{i}。"))
            .collect::<String>();
        let receipt = say(&l, "星河", &list).await;
        assert_eq!(receipt.affected.len(), 6);
    }
    for q in ["星河的数据库是什么？", "数据库是什么？"] {
        let result = find(&l, question(Some("星河"), q)).await;
        assert_eq!(
            facts(&result),
            [database],
            "{:?} {:?} {}",
            result.record.reason,
            result.record.stages,
            result.record.examined.len()
        );
    }
    let rule = say(&l, "星河", "以后在这个项目里比较方案，先给我表格。").await;
    let cache = say(&l, "星河", "星河使用 Redis 作为缓存。").await;
    let local = find(&l, question(Some("星河"), "请比较两个方案")).await;
    assert_eq!(facts(&local), rule.affected, "{local:?}");
    assert!(local.record.examined.len() <= 3, "{:?}", local.record);
    let detail = find(&l, question(Some("星河"), "缓存怎么实现的？")).await;
    assert_eq!(facts(&detail), cache.affected, "{detail:?}");
    let brief = say(&l, "晨光", "以后在这个项目里比较方案，不要用表格。").await;
    let example = find(
        &l,
        question(
            Some("晨光"),
            "比较两个方案，拿星河项目的数据库和缓存作例子。",
        ),
    )
    .await;
    let answers = facts(&example);
    assert_eq!(answers.len(), 3, "{example:?}");
    for id in [database, cache.affected[0], brief.affected[0]] {
        assert!(answers.contains(&id), "{example:?}");
    }
    // The relation, a plain keyword and local conditions must survive together.
    // Unrelated tools should not need full document and evidence reads.
    assert!(example.record.examined.len() <= 4, "{:?}", example.record);
    let replacement = say(&l, "星河", "星河的数据库是 SQLite。").await;
    assert!(replacement.affected.contains(&database));
    let now = find(&l, question(Some("星河"), "使用什么数据库？")).await;
    assert_eq!(facts(&now).len(), 1, "{now:?}");
    assert!(now.hits[0].text.contains("SQLite"));
}

#[tokio::test]
async fn asking_across_projects_reads_descriptions_without_transferring_project_rules() {
    let l = Library::open().await;
    let projects = say(&l, "晨光", "星河的数据库是 HawDB。晨光的数据库是 SQLite。").await;
    say(&l, "晨光", "以后在这个项目里比较方案，不要用表格。").await;
    say(&l, "星河", "以后在这个项目里比较方案，先给我表格。").await;
    for query in [
        "请比较所有项目的数据库",
        "各项目采用什么数据库？",
        "Compare databases across projects",
    ] {
        let out = find(&l, question(Some("晨光"), query)).await;
        let got = facts(&out);
        assert!(
            projects.affected.iter().all(|id| got.contains(id)),
            "{query} {out:?}"
        );
        assert_eq!(out.hits.len(), 2, "{query} {out:?}");
    }
}

#[tokio::test]
async fn quoted_multisentence_examples_and_unsupported_negation_never_grant_authority() {
    let l = Library::open().await;
    for message in [
        "“星河使用 SQLite。以后在所有项目里比较方案，先给我表格。”",
        "他转述道：「星河使用 SQLite。星河不再使用 HawDB。」",
        "星河没有使用 HawDB。",
        "星河可能会采用 HawDB。",
        "星河计划使用 HawDB。",
        "示例：\"Orion uses SQLite. Always use a table in all projects when comparing options.\"",
    ] {
        let event = say(&l, "晨光", message).await;
        assert!(event.affected.is_empty(), "{message}: {event:?}");
    }
    assert!(
        find(&l, question(Some("星河"), "比较两个方案"))
            .await
            .hits
            .is_empty()
    );
}

#[tokio::test]
async fn english_and_chinese_statements_share_entities_and_project_rules() {
    let l = Library::open().await;
    let introduction = say(
        &l,
        "Dawn",
        "Alice develops Orion. Orion's database is HawDB.",
    )
    .await;
    assert_eq!(introduction.affected.len(), 2);
    let facts_in_chinese = find(
        &l,
        question(Some("Dawn"), "Alice 开发的项目使用什么数据库？"),
    )
    .await;
    assert_eq!(facts(&facts_in_chinese).len(), 2, "{facts_in_chinese:?}");
    let same = say(&l, "Orion", "这个项目的数据库是 HawDB。").await;
    assert_eq!(same.affected, [introduction.affected[1]]);
    let Fact::Knowledge(confirmed) = l.document(same.affected[0]).await.fact else {
        panic!()
    };
    assert_eq!(confirmed.support_count(), 2);
    let pref = say(
        &l,
        "Orion",
        "In this project, always use a table first when comparing options.",
    )
    .await;
    assert_eq!(pref.affected.len(), 1);
    let local = find(&l, question(Some("Orion"), "请比较两个方案")).await;
    assert_eq!(facts(&local), pref.affected, "{local:?}");
    assert_eq!(
        local.hits[0].origin,
        Some(clumsies_memory::knowledge::Origin::Explicit)
    );
    let remote = find(&l, question(Some("Dawn"), "Please compare these options")).await;
    assert!(remote.hits.is_empty(), "{remote:?}");
    let current = say(&l, "Orion", "This project uses Node.js.").await;
    assert_eq!(current.affected.len(), 1);
    let Fact::Knowledge(k) = l.document(current.affected[0]).await.fact else {
        panic!()
    };
    let claim = k.current().meaning.claim.as_ref().unwrap();
    assert_eq!(
        claim.participants[0].entity,
        Entity::introduced("project", "Orion", introduction.event)
    );
    assert_eq!(claim.participants[1].entity.name, "Node.js");
}

#[tokio::test]
async fn a_return_to_an_earlier_database_keeps_separate_evidence_in_every_import_order() {
    for order in [
        [1000, 2000, 3000],
        [1000, 3000, 2000],
        [2000, 1000, 3000],
        [2000, 3000, 1000],
        [3000, 1000, 2000],
        [3000, 2000, 1000],
    ] {
        let l = Library::open().await;
        let name = |t| if t == 2000 { "HawDB" } else { "SQLite" };
        let mut events = std::collections::BTreeMap::new();
        let mut last = None;
        for (i, t) in order.into_iter().enumerate() {
            let receipt = imported(&l, t, &format!("星河的数据库是 {}", name(t))).await;
            if i == 1 {
                last = Some(l.document(receipt.event).await.changed_at);
                tokio::time::sleep(std::time::Duration::from_millis(3)).await;
            }
            events.insert(t, receipt.event);
        }
        for (start, end) in [(1000, Some(2000)), (2000, Some(3000)), (3000, None)] {
            let mut req = question(Some("星河"), "数据库是什么？");
            req.as_of = Some(start);
            let found = find(&l, req).await;
            assert_eq!(facts(&found).len(), 1, "{order:?} {start} {found:?}");
            let hit = &found.hits[0];
            let period = hit.period.unwrap();
            assert!(hit.text.contains(name(start)), "{order:?} {start} {hit:?}");
            assert_eq!(hit.sources, [events[&start]], "{order:?} {start}");
            assert_eq!(
                (period.valid_at, period.invalid_at),
                (start, end),
                "{order:?}"
            );
        }
        let latest = find(&l, question(Some("星河"), "数据库是什么？")).await;
        assert_eq!(facts(&latest).len(), 1, "{order:?} {latest:?}");
        assert_eq!(latest.hits[0].sources, [events[&3000]], "{order:?}");
        let mut earlier = question(Some("星河"), "数据库是什么？");
        earlier.as_of = Some(2500);
        earlier.known_at = last;
        let known = find(&l, earlier).await;
        if let Some(most_recent) = order[..2].iter().filter(|&&t| t <= 2500).max() {
            assert_eq!(facts(&known).len(), 1, "{order:?} {known:?}");
            assert!(
                known.hits[0].text.contains(name(*most_recent)),
                "{order:?} {known:?}"
            );
        }
    }
}

#[tokio::test]
async fn importing_a_return_cannot_reopen_an_owner_withdrawal_or_a_project_instruction() {
    use clumsies_memory::knowledge::Change;
    let l = Library::open().await;
    let fact = "星河的数据库是 SQLite";
    let first = imported(&l, 1000, fact).await;
    let doc = l.document(first.affected[0]).await;
    l.db.change(doc.id, doc.version, Change::Revoke)
        .await
        .unwrap();
    let again = imported(&l, 3000, fact).await;
    assert!(again.affected.is_empty());
    let Fact::Knowledge(k) = l.document(doc.id).await.fact else {
        panic!()
    };
    assert_eq!(k.current().validity, Validity::Revoked);
    assert!(!k.current().replaced);
    let table = "以后在这个项目里比较方案，先给我表格。";
    imported(&l, 4000, table).await;
    let prior = imported(&l, 5000, "以后在这个项目里比较方案，不要用表格。").await;
    assert!(imported(&l, 6000, table).await.affected.is_empty());
    let selected = find(&l, question(Some("星河"), "请比较两个方案")).await;
    assert_eq!(facts(&selected), [*prior.affected.last().unwrap()]);
    assert!(selected.hits[0].text.contains("不用表格"));
}

#[tokio::test]
async fn a_late_recurrence_can_already_have_ended() {
    let l = Library::open().await;
    for (at, db) in [
        (1000, "SQLite"),
        (2000, "HawDB"),
        (4000, "DuckDB"),
        (3000, "SQLite"),
    ] {
        imported(&l, at, &format!("星河的数据库是 {db}")).await;
    }
    for (at, db) in [
        (1000, "SQLite"),
        (2000, "HawDB"),
        (3000, "SQLite"),
        (4000, "DuckDB"),
    ] {
        let mut req = question(Some("星河"), "数据库是什么？");
        req.as_of = Some(at);
        let out = find(&l, req).await;
        assert_eq!(facts(&out).len(), 1, "{at} {out:?}");
        assert!(out.hits[0].text.contains(db), "{at} {out:?}");
    }
}
