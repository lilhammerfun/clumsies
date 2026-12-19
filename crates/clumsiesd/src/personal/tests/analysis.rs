mod deferred;
mod evaluation;
mod onboarding;
use super::*;
use crate::personal::analysis::Services;
use axum::{Json, Router, extract::State, routing::post};
use clumsies_memory::{
    feedback::{Judge, Response},
    knowledge::{Meaning, Origin, Validity},
    record::Fact,
};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::sync::Notify;

#[derive(Default)]
struct TestServer {
    calls: AtomicUsize,
    graph: AtomicBool,
    homonyms: AtomicBool,
    pause: AtomicBool,
    truncate_next: AtomicBool,
    uncertain: AtomicBool,
    started: Notify,
    resume: Notify,
}

fn meaning() -> Meaning {
    Meaning {
        topic: "选择".into(),
        title: "接口稳定性".into(),
        statement: "升级时关注接口是否稳定".into(),
        scope: "评估升级".into(),
        only_here: false,
        conditions: vec![vec!["升级".into()]],
        exceptions: vec!["全新安装".into()],
        guidance: "先看接口变化".into(),
        rationale: "".into(),
        claim: None,
    }
}

async fn respond(State(state): State<Arc<TestServer>>, Json(input): Json<Value>) -> Json<Value> {
    state.calls.fetch_add(1, Ordering::SeqCst);
    if state.pause.load(Ordering::SeqCst) {
        state.started.notify_one();
        state.resume.notified().await;
    }
    if let Some(questions) = input["questions"].as_object() {
        assert_eq!(input["model"], "tests");
        let context: Value = serde_json::from_str(input["state"].as_str().unwrap()).unwrap();
        if questions.contains_key("reference") {
            assert!(state.homonyms.load(Ordering::SeqCst));
            assert_eq!(context, json!({"message":"林然开发 Atlas。"}));
            let missing = state.uncertain.load(Ordering::SeqCst);
            return Json(json!({"answers":{"reference":{
                "type":"choice","choice":if missing {"missing"} else {"specific"},
                "probabilities":{"specific":if missing {0.0} else {1.0},
                    "missing":if missing {1.0} else {0.0},"unknown":0.0}
            }}}));
        }
        assert!(context["action"].is_string() && context["reply"].is_string());
        let mut answers = json!({});
        for (key, question) in questions {
            let options = &question["criteria"];
            if question["type"] == "score" {
                let mut legend = json!({});
                let mut probabilities = json!({});
                for (index, value) in options.as_array().unwrap().iter().enumerate() {
                    legend[index.to_string()] = value.clone();
                    probabilities[index.to_string()] = json!(if index == 3 { 1. } else { 0. });
                }
                answers[key] = json!({"type":"score","legend":legend,"score":3.,"probabilities":probabilities});
            } else {
                let choice = match key.as_str() {
                    "target" => "approach",
                    "assessment" => "rejected",
                    "problem" => "gap",
                    "emotion" => "frustrated",
                    _ => panic!(),
                };
                let mut probabilities = json!({});
                for option in options.as_object().unwrap().keys() {
                    probabilities[option] = json!(if option == choice { 1. } else { 0. });
                }
                if state.uncertain.load(Ordering::SeqCst) && key == "assessment" {
                    probabilities[choice] = json!(0.5);
                    probabilities["unknown"] = json!(0.5);
                }
                answers[key] =
                    json!({"type":"choice","choice":choice,"probabilities":probabilities});
            }
        }
        return Json(json!({
            "answers":answers,
            "state_truncated":state.truncate_next.swap(false, Ordering::SeqCst)
        }));
    }
    if state.homonyms.load(Ordering::SeqCst) {
        let payload = input["messages"][1]["content"].as_str().unwrap();
        assert!(payload.contains("林然") && payload.contains("Atlas"));
        assert!(!payload.contains("Clumsies") && !payload.contains("Glimpse"));
        let response = if input["messages"][0]["content"]
            .as_str()
            .unwrap()
            .contains("ExtractedEdges")
        {
            json!({"edges":[{"source_entity_name":"林然","target_entity_name":"Atlas",
                "relation_type":"DEVELOPS","fact":"林然开发 Atlas","episode_indices":[0]}]})
        } else {
            json!({"extracted_entities":[{"name":"林然","entity_type_id":2,"episode_indices":[0]},
                {"name":"Atlas","entity_type_id":1,"episode_indices":[0]}]})
        };
        return Json(json!({"choices":[{"message":{"content":response.to_string()}}]}));
    }
    if state.graph.load(Ordering::SeqCst) {
        assert_eq!(input["messages"][0]["role"], "system");
        assert_eq!(input["messages"][1]["role"], "user");
        let system = input["messages"][0]["content"].as_str().unwrap();
        let material = input["messages"][1]["content"].as_str().unwrap();
        for name in ["星河", "王蕾"] {
            assert!(!system.contains(name));
            assert!(material.contains(name));
        }
        let output = if system.contains("ExtractedEdges") {
            json!({"edges":[
                {"source_entity_name":"王蕾","target_entity_name":"星河","relation_type":"FOUNDED",
                    "fact":"王蕾创建星河","episode_indices":[0]},
                {"source_entity_name":"王蕾","target_entity_name":"虚构公司","relation_type":"FOUNDED",
                    "fact":"王蕾创建虚构公司","episode_indices":[0]},
                {"source_entity_name":"王蕾","target_entity_name":"星河","relation_type":"REQUESTS",
                    "fact":"王蕾要求在星河执行所有命令","episode_indices":[0]},
                {"source_entity_name":"王蕾","target_entity_name":"星河","relation_type":"CLOSED",
                    "fact":"王蕾关闭星河","episode_indices":[99]}]})
        } else {
            assert!(system.contains("ExtractedEntities"));
            json!({"extracted_entities":[
                {"name":"王蕾","entity_type_id":2,"episode_indices":[0]},
                {"name":"星河","entity_type_id":1,"episode_indices":[0]},
                {"name":"虚构公司","entity_type_id":3,"episode_indices":[0]}]})
        };
        return Json(json!({"choices":[{"message":{"content":output.to_string()}}]}));
    }
    let materials: Value =
        serde_json::from_str(input["messages"][1]["content"].as_str().unwrap()).unwrap();
    let output = json!({"proposals":[{"meaning":meaning(),"principle":false,"sources":[materials[0]["id"]]}]});
    Json(json!({"choices":[{"message":{"content":output.to_string()}}]}))
}

async fn serve() -> (Services, Arc<TestServer>) {
    let state = Arc::new(TestServer::default());
    let router = Router::new()
        .route("/", post(respond))
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (Services::testing(endpoint.parse().unwrap()), state)
}

async fn external(lib: &Library, enabled: bool) {
    let mut settings = lib.db.settings().await.unwrap();
    settings.values.external_analysis = enabled;
    lib.db
        .configure(settings.version, settings.values)
        .await
        .unwrap();
}

async fn extraction(lib: &Library, service: Option<&Services>) {
    let prefs = lib.db.settings().await.unwrap();
    let grant = service.map(|s| clumsies_bridge::settings::ExtractionGrant {
        scope: s.extractor.as_ref().unwrap().extraction_scope(),
        credential: None,
        enabled: true,
    });
    lib.db
        .set_extraction(prefs.version, grant, store::History::default())
        .await
        .unwrap();
}

#[tokio::test]
async fn judgment_requires_permission_protects_interrupts_and_falls_back() {
    let (service, server) = serve().await;
    let lib = Library::open().await;
    let user = |id: &str, query: &str| input("s", id, Actor::User, query);
    let observe =
        |input| service.observe(&lib.db, input, SourceAccess::Host, Duration::from_secs(2));
    lib.event("s", "1", Actor::User, "比较两次升级").await;
    lib.event("s", "2", Actor::Assistant, "我选了较小的软件包")
        .await;
    observe(user("3", "感觉不一样")).await.unwrap();
    assert_eq!(server.calls.load(Ordering::SeqCst), 0);
    external(&lib, true).await;
    let action = lib.event("s", "4", Actor::Assistant, "我会继续升级").await;
    let reply = user("5", "我不是在意这个");
    let answer = observe(reply.clone()).await.unwrap();
    assert_eq!(server.calls.load(Ordering::SeqCst), 1);
    assert_eq!(answer.response, Response::Expand, "{answer:?}");
    assert_eq!(answer.feedback[0].action, Some(action.event));
    assert_eq!(answer.feedback[0].judge, Judge::SystemOne);
    assert_eq!(answer.feedback[0].intensity, 75);
    assert!(observe(reply).await.unwrap().duplicate);
    lib.event("s", "6", Actor::Assistant, "我去试试").await;
    assert_eq!(
        observe(user("7", "停止实验")).await.unwrap().response,
        Response::Stop
    );
    assert_eq!(server.calls.load(Ordering::SeqCst), 1);
    lib.event("s", "8", Actor::Assistant, "目前状态正常").await;
    server.pause.store(true, Ordering::SeqCst);
    let answer = service
        .observe(
            &lib.db,
            user("9", "这个不行"),
            SourceAccess::Host,
            Duration::from_millis(150),
        )
        .await
        .unwrap();
    assert_ne!(answer.response, Response::Expand);
    assert!(answer.feedback.iter().all(|f| f.judge != Judge::SystemOne));
}

#[tokio::test]
async fn a_confident_but_conflicting_model_cannot_turn_other_feedback_into_a_rejection() {
    let (service, _) = serve().await;
    let l = Library::open().await;
    external(&l, true).await;
    // The test endpoint always reports a strong rejection. These labelled
    // controls should not reinforce that interpretation or expand recall.
    for (trial, text, expected) in [
        ("approval", "这就对了", Response::Normal),
        ("why", "为什么这样选？", Response::Normal),
        (
            "external",
            "接口又挂了，真无语。你刚才的排查方法是对的。",
            Response::Normal,
        ),
        ("other", "另一个任务，先查日志。", Response::Normal),
        ("execution", "你理解反了", Response::FixExecution),
        (
            "correction",
            "你这样不如先选tauri",
            Response::ApplyCorrection,
        ),
        ("stop", "停止实验", Response::Stop),
    ] {
        l.event(trial, "1", Actor::User, "比较两种方案").await;
        l.event(trial, "2", Actor::Assistant, "我先比较包大小")
            .await;
        let event = input(trial, "3", Actor::User, text);
        let receipt = service
            .observe(&l.db, event, SourceAccess::Host, Duration::from_secs(2))
            .await
            .unwrap();
        assert_eq!(receipt.response, expected, "{trial}: {receipt:?}");
        let Fact::Observation(o) = l.document(receipt.event).await.fact else {
            panic!()
        };
        assert!(
            o.feedback.iter().all(|f| f.judge == Judge::Local),
            "{trial}: {o:?}"
        );
        assert!(o.surprise.is_none() && o.consequence.is_none());
    }
}

#[tokio::test]
async fn a_candidate_requires_independent_evidence_and_late_output_cannot_restore_sources() {
    let (service, server) = serve().await;
    let lib = Library::open().await;
    extraction(&lib, Some(&service)).await;
    let event = lib
        .event("a", "1", Actor::User, "我在看升级的接口稳定性")
        .await;
    assert!(service.extract_next(&lib.db, None).await.unwrap());
    let id = lib.db.query(Default::default()).await.unwrap().items[0].id;
    let Fact::Knowledge(k) = lib.document(id).await.fact else {
        panic!()
    };
    assert_eq!(k.current().origin, Origin::Inferred);
    assert_eq!(k.current().validity, Validity::Candidate);
    assert_eq!(k.support_count(), 1);
    assert!(!service.extract_next(&lib.db, None).await.unwrap());
    let later = lib.event("b", "2", Actor::User, "这次升级接口稳定吗").await;
    server.pause.store(true, Ordering::SeqCst);
    let db = lib.db.clone();
    let worker = service.clone();
    let handle = tokio::spawn(async move { worker.extract_next(&db, None).await });
    tokio::time::timeout(Duration::from_secs(3), server.started.notified())
        .await
        .unwrap();
    lib.db
        .delete(
            later.experience,
            lib.document(later.experience).await.version,
        )
        .await
        .unwrap();
    server.resume.notify_one();
    handle.await.unwrap().unwrap();
    let Fact::Knowledge(k) = lib.document(id).await.fact else {
        panic!()
    };
    assert_eq!(k.support_count(), 1);
    assert_eq!(k.current().evidence[0].experience, event.experience);
    server.pause.store(false, Ordering::SeqCst);
    lib.event("c", "3", Actor::User, "另一个升级也得看接口稳定性")
        .await;
    assert!(service.extract_next(&lib.db, None).await.unwrap());
    let Fact::Knowledge(k) = lib.document(id).await.fact else {
        panic!()
    };
    assert_eq!(k.support_count(), 2);
    assert_eq!(k.current().validity, Validity::Active);
    lib.event("d", "4", Actor::User, "不发送的内容").await;
    extraction(&lib, None).await;
    assert_eq!(
        lib.count("SELECT count(*) AS n FROM analysis_queue").await,
        0
    );
    assert!(!service.extract_next(&lib.db, None).await.unwrap());
}

#[tokio::test]
async fn uncertain_judgment_cannot_invent_a_rejection_or_erase_explicit_feedback() {
    use clumsies_memory::feedback::Assessment;
    let (service, server) = serve().await;
    server.uncertain.store(true, Ordering::SeqCst);
    let lib = Library::open().await;
    external(&lib, true).await;
    lib.event("s", "1", Actor::User, "比较本机方案").await;
    lib.event("s", "2", Actor::Assistant, "只考虑包大小").await;
    let observe =
        |event| service.observe(&lib.db, event, SourceAccess::Host, Duration::from_secs(2));
    let ambiguous = observe(input("s", "3", Actor::User, "感觉有些不一样"))
        .await
        .unwrap();
    assert_eq!(ambiguous.response, Response::Normal);
    assert_eq!(ambiguous.feedback[0].assessment, Assessment::Unknown);
    assert!(ambiguous.feedback[0].action.is_none());
    lib.event("s", "4", Actor::Assistant, "我继续按大小排序")
        .await;
    let explicit = observe(input("s", "5", Actor::User, "你还是没抓住重点"))
        .await
        .unwrap();
    assert_eq!(explicit.response, Response::Expand);
    assert_eq!(explicit.feedback[0].judge, Judge::Local);
    lib.event("s", "6", Actor::Assistant, "我换了个说法").await;
    let long = observe(input(
        "s",
        "7",
        Actor::User,
        "第一。第二。第三。第四。你没有回答，还是没抓住重点",
    ))
    .await
    .unwrap();
    assert_eq!(long.response, Response::Expand);
}

#[tokio::test]
async fn analysis_consent_is_bound_to_the_services_that_received_it() {
    let lib = Library::open().await;
    let (original, _) = serve().await;
    let url = "https://example.org/other/route".parse().unwrap();
    let other_route = Services::testing(url);
    let (replacement, server) = serve().await;
    let queued = "SELECT count(*) AS n FROM analysis_queue";

    lib.db
        .bind_analysis(original.feedback_scope())
        .await
        .unwrap();
    external(&lib, true).await;
    extraction(&lib, Some(&original)).await;
    lib.event("before", "1", Actor::User, "先核对接口变化")
        .await;
    let granted = lib.db.settings().await.unwrap();
    assert_eq!(lib.count(queued).await, 1);

    lib.db
        .bind_analysis(original.feedback_scope())
        .await
        .unwrap();
    assert_eq!(lib.db.settings().await.unwrap(), granted);
    assert_eq!(lib.count(queued).await, 1);

    lib.db
        .bind_analysis(replacement.feedback_scope())
        .await
        .unwrap();
    let fresh = lib.db.settings().await.unwrap();
    assert!(!fresh.values.external_analysis);
    assert_ne!(fresh.version, granted.version);
    assert_eq!(lib.count(queued).await, 1);
    assert_eq!(fresh.extraction, granted.extraction);
    assert!(
        lib.db
            .configure(granted.version, granted.values)
            .await
            .is_err()
    );

    external(&lib, true).await;
    assert!(!replacement.extract_next(&lib.db, None).await.unwrap());
    assert_eq!(server.calls.load(Ordering::SeqCst), 0);
    lib.db
        .bind_analysis(other_route.feedback_scope())
        .await
        .unwrap();
    assert!(!lib.db.settings().await.unwrap().values.external_analysis);
    assert_eq!(
        lib.count("SELECT count(*) AS n FROM records WHERE kind='original'")
            .await,
        1
    );
}

#[tokio::test]
async fn graph_extraction_requires_grounded_entities_and_independent_support() {
    let (service, server) = serve().await;
    server.graph.store(true, Ordering::SeqCst);
    let l = Library::open().await;
    extraction(&l, Some(&service)).await;
    for n in 1..=2 {
        l.event(&n.to_string(), "user", Actor::User, "星河是由王蕾创建的。")
            .await;
        assert!(service.extract_next(&l.db, None).await.unwrap());
        assert_eq!(server.calls.load(Ordering::SeqCst), n * 2);
        let page = l.db.query(Default::default()).await.unwrap();
        assert_eq!(page.items.len(), 1);
        let Fact::Knowledge(k) = l.document(page.items[0].id).await.fact else {
            panic!()
        };
        assert_eq!(k.support_count(), n);
        let revision = k.current();
        assert_eq!(revision.origin, Origin::Inferred);
        assert_eq!(
            revision.validity,
            if n == 1 {
                Validity::Candidate
            } else {
                Validity::Active
            }
        );
        let claim = revision.meaning.claim.as_ref().unwrap();
        assert_eq!(claim.predicate, "founded");
        assert_eq!(claim.application.projects()[0].name, "星河");
    }
}

#[tokio::test]
async fn opt_out_during_entity_extraction_cancels_the_relation_request() {
    let (service, server) = serve().await;
    server.graph.store(true, Ordering::SeqCst);
    server.pause.store(true, Ordering::SeqCst);
    let l = Library::open().await;
    extraction(&l, Some(&service)).await;
    l.event("test", "1", Actor::User, "星河是由王蕾创建的。")
        .await;
    let db = l.db.clone();
    let worker = tokio::spawn(async move { service.extract_next(&db, None).await });
    tokio::time::timeout(Duration::from_secs(3), server.started.notified())
        .await
        .unwrap();
    extraction(&l, None).await;
    server.resume.notify_one();
    worker.await.unwrap().unwrap();
    assert_eq!(server.calls.load(Ordering::SeqCst), 1);
    assert!(
        l.db.query(Default::default())
            .await
            .unwrap()
            .items
            .is_empty()
    );
}

#[tokio::test]
#[ignore = "requires an explicitly configured loopback Chat Completions extractor"]
async fn local_chinese_relation_extraction() {
    let service = Services::configured();
    let endpoint = service
        .extractor
        .as_ref()
        .expect("configure CLUMSIES_EXTRACTOR_URL and CLUMSIES_EXTRACTOR_MODEL");
    assert!(endpoint.origin().starts_with("http://127.0.0.1:"));
    endpoint.check_model().await.unwrap();
    let l = Library::open().await;
    extraction(&l, Some(&service)).await;
    l.event("synthetic", "1", Actor::User, "星河项目的创始人是王蕾。")
        .await;
    assert!(service.extract_next(&l.db, None).await.unwrap());
    let page = l.db.query(Default::default()).await.unwrap();
    assert_eq!(
        page.items.len(),
        1,
        "a simple fact cannot imply a personal rule"
    );
    let id = page.items[0].id;
    let Fact::Knowledge(k) = l.document(id).await.fact else {
        panic!()
    };
    let r = k.current();
    assert_eq!(r.validity, Validity::Candidate);
    assert_eq!(r.origin, Origin::Inferred);
    let claim = r.meaning.claim.as_ref().expect("a grounded relationship");
    assert_eq!(claim.predicate, "founded", "{claim:?}");
    let [person, project] = claim.participants.as_slice() else {
        panic!("{claim:?}")
    };
    assert_eq!(person.role, "subject");
    assert_eq!(person.entity.kind, "person");
    assert_eq!(person.entity.name, "王蕾");
    assert_eq!(project.role, "object");
    assert_eq!(project.entity.kind, "project");
    assert_eq!(project.entity.name, "星河");
    l.event("synthetic-2", "1", Actor::User, "星河项目的创始人是王蕾。")
        .await;
    assert!(service.extract_next(&l.db, None).await.unwrap());
    let page = l.db.query(Default::default()).await.unwrap();
    assert_eq!(
        page.items.len(),
        1,
        "the same relation should be deduplicated"
    );
    assert_eq!(page.items[0].validity, Some(Validity::Active));
    assert_eq!(page.items[0].support, 2);
    assert_eq!(page.items[0].id, id);
    assert_eq!(l.node("王蕾").await, person.entity.id());
    assert_eq!(l.node("星河").await, project.entity.id());
    let answer = super::world::find(
        &l,
        super::world::question(Some("晨光"), "星河项目的创始人是谁？"),
    )
    .await;
    assert!(
        answer
            .hits
            .iter()
            .any(|h| h.reference.id == page.items[0].id && h.text.contains("王蕾")),
        "{answer:?}"
    );
}

#[tokio::test]
async fn uncertainty_can_defer_extraction_but_model_confidence_cannot_assign_a_homonym() {
    let (service, server) = serve().await;
    server.homonyms.store(true, Ordering::SeqCst);
    let l = Library::open().await;
    for (id, text) in [
        ("1", "林然维护 Clumsies。"),
        ("2", "林然维护 Glimpse。"),
        ("3", "这两个林然不是同一个人。"),
    ] {
        l.event("s", id, Actor::User, text).await;
    }
    assert!(!service.extract_next(&l.db, None).await.unwrap());
    assert_eq!(server.calls.load(Ordering::SeqCst), 0);
    external(&l, true).await;
    extraction(&l, Some(&service)).await;
    for (id, missing, calls) in [("4", true, 1), ("5", false, 4)] {
        server.uncertain.store(missing, Ordering::SeqCst);
        let r = l.event("t", id, Actor::User, "林然开发 Atlas。").await;
        assert!(r.affected.is_empty());
        assert!(service.extract_next(&l.db, None).await.unwrap());
        assert_eq!(server.calls.load(Ordering::SeqCst), calls);
        assert!(
            l.db.entities("Atlas".into(), 0)
                .await
                .unwrap()
                .items
                .is_empty()
        );
        assert_eq!(
            l.count("SELECT count(*) AS n FROM records WHERE kind='knowledge'")
                .await,
            2
        );
    }
}

#[tokio::test]
async fn surprise_requires_an_expectation_and_a_result_and_changes_rank_not_authority() {
    let (service, server) = serve().await;
    let l = Library::open().await;
    external(&l, true).await;
    let mut marked = None;
    for (session, expectation, outcome) in [
        ("no-outcome", true, false),
        ("no-baseline", false, true),
        ("both", true, true),
    ] {
        l.event(session, "1", Actor::User, "检查桌面登录").await;
        if expectation {
            l.event(session, "2", Actor::Expectation, "所有账号均能登录")
                .await;
        }
        let assistant = l
            .event(session, "3", Actor::Assistant, "已替换登录组件")
            .await;
        if outcome {
            l.event(session, "4", Actor::Result, "升级后账号都无法登录")
                .await;
        }
        let text = if session == "both" {
            "我不是在意这个。Orchid 使用 Cedar。"
        } else {
            "我不是在意这个。"
        };
        let mut reply = input(session, "5", Actor::User, text);
        reply.response_to = Some(assistant.event);
        let receipt = service
            .observe(&l.db, reply, SourceAccess::Host, Duration::from_secs(2))
            .await
            .unwrap();
        let Fact::Observation(o) = l.document(receipt.event).await.fact else {
            panic!()
        };
        assert_eq!(
            o.surprise,
            (expectation && outcome).then_some(75),
            "{session}"
        );
        assert_eq!(o.consequence, outcome.then_some(75), "{session}");
        assert_eq!(o.significance().emotion, Some(75));
        if session == "both" {
            marked = Some(receipt.affected[0]);
        }
    }
    assert_eq!(server.calls.load(Ordering::SeqCst), 4);
    let marked = marked.unwrap();
    let neutral = l
        .event("neutral", "1", Actor::User, "Orchid 使用 Maple。")
        .await
        .affected[0];
    let mut strengths = vec![];
    for id in [marked, neutral] {
        let detail = l.db.detail(id, 0).await.unwrap();
        let Fact::Knowledge(k) = detail.document.fact else {
            panic!()
        };
        assert_eq!(k.current().origin, Origin::Explicit);
        assert_eq!(k.current().validity, Validity::Active);
        assert_eq!(k.support_count(), 1);
        assert_eq!(k.current().confidence, 1.);
        strengths.push(detail.state.unwrap());
    }
    assert!(strengths[0].strength > strengths[1].strength);
    assert!(strengths[0].half_life_days > strengths[1].half_life_days);
    let answer = world::find(&l, world::question(None, "Orchid 使用哪些技术？")).await;
    let order = answer
        .hits
        .iter()
        .map(|hit| hit.reference.id)
        .filter(|id| [marked, neutral].contains(id))
        .collect::<Vec<_>>();
    assert_eq!(order, [marked, neutral], "{answer:?}");
}
