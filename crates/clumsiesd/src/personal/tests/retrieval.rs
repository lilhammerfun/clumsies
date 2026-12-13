use super::*;
use crate::personal::index::Index;
use clumsies_memory::{
    RuleError,
    feedback::Response,
    knowledge::Change,
    recall::{Outcome, Request, StopReason},
    record::Fact,
};
use std::time::{Duration, Instant};

fn request(session: &str, event: &str, query: &str) -> Request {
    Request {
        session: session.into(),
        host: "test".into(),
        request_id: event.into(),
        query: query.into(),
        response_to: None,
        goal: None,
        historical: false,
        quote: false,
        target: None,
        exclude: Vec::new(),
    }
}
fn index(lib: &Library) -> Index {
    Index::new(lib.db.clone(), lib._dir.path().join("model-cache"))
}

async fn ask(lib: &Library, idx: &Index, event: &str, text: &str) -> Outcome {
    lib.event("work", event, Actor::User, text).await;
    let settings = lib.db.settings().await.unwrap();
    lib.db
        .recall(idx, request("work", event, text), settings, Instant::now())
        .await
        .unwrap()
}

#[tokio::test]
async fn negative_feedback_expands_only_after_a_new_failed_action() {
    let lib = Library::open().await;
    let idx = index(&lib);
    let first = ask(&lib, &idx, "1", "桌面选型为什么这样决定").await;
    assert_eq!(first.record.allowance.allowance_ms, 40);
    lib.event("work", "2", Actor::Assistant, "因为大文件树卡顿")
        .await;
    let prior = lib
        .event(
            "other",
            "1",
            Actor::User,
            "我最看重三端共用一套界面，优先控制长期维护成本",
        )
        .await;
    let correction = ask(&lib, &idx, "3", "你还是没抓住重点").await;
    assert_eq!(
        correction.record.response,
        Response::Expand,
        "{correction:?}"
    );
    assert_eq!(correction.record.previous, Some(first.record.id));
    assert_eq!(correction.record.allowance.allowance_ms, 120);
    assert!(
        correction
            .hits
            .iter()
            .any(|h| h.reference.id == prior.affected[0] && h.text.contains("维护成本")),
        "{correction:?}"
    );
    let retry = ask(&lib, &idx, "3", "你还是没抓住重点").await;
    assert_eq!(retry.record.id, correction.record.id);
    let repeated = ask(&lib, &idx, "4", "还是不对").await;
    assert_eq!(repeated.record.id, correction.record.id);
    lib.event("work", "5", Actor::Assistant, "目的是支持三端")
        .await;
    let third = ask(&lib, &idx, "6", "你还是没抓住重点").await;
    assert_eq!(
        third.record.previous,
        Some(correction.record.id),
        "{third:?}"
    );
    assert_eq!(third.record.allowance.allowance_ms, 300);
    lib.event("work", "7", Actor::Assistant, "共用界面可以降低维护成本")
        .await;
    let why = ask(&lib, &idx, "8", "为什么这么选").await;
    assert_eq!(why.record.allowance.allowance_ms, 40);
    assert_eq!(why.record.response, Response::Normal);
    let stop = ask(&lib, &idx, "9", "立即停止").await;
    assert_eq!(stop.record.reason, StopReason::Stopped);
    assert!(stop.hits.is_empty());
}

#[tokio::test]
async fn recalled_is_not_used_and_stale_graph_or_replay_never_restores_a_revoked_rule() {
    let lib = Library::open().await;
    let idx = index(&lib);
    let first = lib
        .event("memory", "1", Actor::User, "以后比较方案先给我表格")
        .await;
    let id = first.affected[0];
    while idx.flush().await.unwrap() {}
    assert!(idx.status().await.unwrap().ready);
    let graph = idx
        .search(
            "比较方案".into(),
            true,
            false,
            Instant::now() + Duration::from_secs(5),
        )
        .await
        .unwrap();
    assert!(graph.iter().any(|v| v.id == id), "{graph:?}");
    let query = "比较两个搜索引擎";
    let answer = ask(&lib, &idx, "1", query).await;
    assert_eq!(answer.record.used, None);
    let seen = lib.db.detail(id, 0).await.unwrap().recalls.items;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].id, answer.record.id);
    let provided = lib.db.provided(answer.record.id).await.unwrap();
    assert!(
        provided
            .iter()
            .any(|offer| offer.item.as_ref().is_some_and(|i| i.id == id)
                && offer.adopted.is_none()
                && !offer.changed)
    );
    let reference = answer
        .hits
        .iter()
        .find(|h| h.reference.id == id)
        .unwrap_or_else(|| panic!("{answer:?}"))
        .reference;
    assert!(matches!(
        lib.db
            .adopt(
                "test".into(),
                "other".into(),
                answer.record.id,
                vec![reference]
            )
            .await,
        Err(Error::Denied)
    ));
    let mut invalid = reference;
    invalid.revision = Id::new_v4();
    assert!(matches!(
        lib.db
            .adopt(
                "test".into(),
                "work".into(),
                answer.record.id,
                vec![invalid]
            )
            .await,
        Err(Error::Rule(RuleError::Invalid(_)))
    ));
    let record = lib
        .db
        .adopt(
            "test".into(),
            "work".into(),
            answer.record.id,
            vec![reference],
        )
        .await
        .unwrap();
    assert_eq!(record.used, Some(vec![reference]));
    let version = lib.document(id).await.version;
    lib.db.change(id, version, Change::Revoke).await.unwrap();
    for key in ["1", "2"] {
        let answer = ask(&lib, &idx, key, query).await;
        assert!(
            !answer
                .hits
                .iter()
                .any(|h| h.text.contains("表格") || h.reference.id == id),
            "{answer:?}"
        );
    }
    while idx.flush().await.unwrap() {}
    let graph = idx
        .search(
            "比较方案".into(),
            true,
            false,
            Instant::now() + Duration::from_secs(5),
        )
        .await
        .unwrap();
    assert!(
        !graph.iter().any(|v| v.id == id && !v.neighbor),
        "{graph:?}"
    );
}

#[tokio::test]
async fn original_requests_require_consent_and_cannot_quote_a_summary() {
    let lib = Library::open().await;
    let idx = index(&lib);
    let original = "我当时选择原生桌面，是为了学习 macOS 开发。原参数 500";
    let first = lib.event("past", "1", Actor::User, original).await;
    let mut req = request("other", "1", "我当时选择原生桌面的原话是什么");
    req.target = Some(first.event);
    let settings = lib.db.settings().await.unwrap();
    let denied = lib
        .db
        .recall(&idx, req.clone(), settings.clone(), Instant::now())
        .await
        .unwrap();
    assert!(!denied.hits.iter().any(|v| v.verbatim));
    let mut enabled = settings.values;
    enabled.quote_originals = true;
    let settings = lib.db.configure(settings.version, enabled).await.unwrap();
    req.request_id = "2".into();
    let result = lib
        .db
        .recall(&idx, req.clone(), settings.clone(), Instant::now())
        .await
        .unwrap();
    assert!(
        result.hits.iter().any(|v| v.verbatim && v.text == original),
        "{result:?}"
    );
    let root = lib.document(first.experience).await;
    let Fact::Experience(_) = root.fact else {
        panic!()
    };
    lib.db
        .release_originals(root.id, root.version)
        .await
        .unwrap();
    req.request_id = "3".into();
    let gone = lib
        .db
        .recall(&idx, req, settings, Instant::now())
        .await
        .unwrap();
    assert!(!gone.hits.iter().any(|v| v.verbatim));
    assert!(!gone.missing.is_empty());
}

#[tokio::test]
async fn a_sufficient_instruction_stops_early_and_unrelated_personal_facts_stay_private() {
    let lib = Library::open().await;
    let idx = index(&lib);
    let personal = lib
        .event("me", "n", Actor::User, "我的名字是林川")
        .await
        .affected[0];
    let table = lib
        .event("format", "t", Actor::User, "以后比较方案先给我表格")
        .await
        .affected[0];
    let answer = ask(&lib, &idx, "compare", "比较两种后端方案").await;
    assert_eq!(answer.record.reason, StopReason::Sufficient);
    assert!(answer.hits.iter().any(|hit| hit.reference.id == table));
    assert!(answer.hits.iter().all(|hit| !hit.text.contains("林川")));
    assert_eq!(answer.record.stages.len(), 1);
    let name = ask(&lib, &idx, "name", "你应该怎么称呼我？").await;
    assert!(name.hits.iter().any(|hit| hit.reference.id == personal));
    let once = ask(&lib, &idx, "once", "比较两个选项，今天口头讲一下").await;
    assert!(
        once.hits
            .iter()
            .all(|hit| !hit.text.contains("表格") && !hit.text.contains("对比表"))
    );
}

#[tokio::test]
async fn shared_memories_do_not_confer_authority_over_another_hosts_actions() {
    let lib = Library::open().await;
    let idx = index(&lib);
    let mut settings = lib.db.settings().await.unwrap();
    settings.values.hosts.push("another".into());
    lib.db
        .configure(settings.version, settings.values)
        .await
        .unwrap();
    let settings = lib.db.settings().await.unwrap();
    let original = lib
        .event("session", "p", Actor::User, "以后比较方案先给我表格")
        .await;
    let action = lib
        .event("session", "a", Actor::Assistant, "这是对比结果")
        .await;
    let mut query = request("session", "query", "比较两种方案");
    query.host = "another".into();
    let outcome = lib
        .db
        .recall(&idx, query.clone(), settings.clone(), Instant::now())
        .await
        .unwrap();
    assert!(
        outcome
            .hits
            .iter()
            .any(|hit| original.affected.contains(&hit.reference.id))
    );
    let mut objection = input("session", "f", Actor::User, "你还是没抓住重点");
    objection.source.host = "another".into();
    objection.response_to = Some(action.event);
    assert!(matches!(
        lib.db
            .observe(objection.clone(), SourceAccess::Host, None)
            .await,
        Err(Error::Rule(RuleError::InvalidTarget))
    ));
    objection.response_to = None;
    objection.experience = Some(action.experience);
    assert!(matches!(
        lib.db.observe(objection, SourceAccess::Host, None).await,
        Err(Error::Rule(RuleError::InvalidTarget))
    ));
    query.request_id = "misdirected".into();
    query.response_to = Some(action.event);
    assert!(matches!(
        lib.db.recall(&idx, query, settings, Instant::now()).await,
        Err(Error::Rule(RuleError::InvalidTarget))
    ));
}

#[tokio::test]
async fn pausing_observations_does_not_leave_a_retrieval_trail_or_allow_stale_replay() {
    let lib = Library::open().await;
    let idx = index(&lib);
    let first = lib
        .event("setup", "first", Actor::User, "以后比较方案先给我表格")
        .await;
    let settings = lib.db.settings().await.unwrap();
    let initial = request("public", "retrieved", "比较两种方案");
    let prior = lib
        .db
        .recall(&idx, initial.clone(), settings.clone(), Instant::now())
        .await
        .unwrap();
    assert!(!prior.hits.is_empty());
    let mut paused = settings.values.clone();
    paused.observe = false;
    let active = lib.db.configure(settings.version, paused).await.unwrap();
    assert!(matches!(
        lib.db.recall(&idx, initial, settings, Instant::now()).await,
        Err(Error::Rule(RuleError::StaleRevision))
    ));
    lib.db
        .write(|tx| {
            tx.exec("DELETE FROM capacity WHERE measured_at>=0", &[])?;
            Ok(())
        })
        .await
        .unwrap();
    let before = lib.count("SELECT count(*) AS n FROM records").await;
    let offered = lib.count("SELECT count(*) AS n FROM offers").await;
    let private = request("private", "secret", "比较两种方案");
    let answer = lib
        .db
        .recall(&idx, private, active, Instant::now())
        .await
        .unwrap();
    assert!(
        answer
            .hits
            .iter()
            .any(|h| first.affected.contains(&h.reference.id))
    );
    assert_eq!(lib.count("SELECT count(*) AS n FROM records").await, before);
    assert_eq!(lib.count("SELECT count(*) AS n FROM offers").await, offered);
    assert_eq!(lib.count("SELECT count(*) AS n FROM recalls").await, 1);
    assert_eq!(lib.count("SELECT count(*) AS n FROM capacity").await, 0);
}
