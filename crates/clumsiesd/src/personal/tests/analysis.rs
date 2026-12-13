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
    pause: AtomicBool,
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
    }
}

async fn respond(State(state): State<Arc<TestServer>>, Json(input): Json<Value>) -> Json<Value> {
    state.calls.fetch_add(1, Ordering::SeqCst);
    if state.pause.load(Ordering::SeqCst) {
        state.started.notify_one();
        state.resume.notified().await;
    }
    if let Some(questions) = input["questions"].as_object() {
        let context: Value = serde_json::from_str(input["state"].as_str().unwrap()).unwrap();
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
        return Json(json!({"answers":answers}));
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
async fn a_candidate_requires_independent_evidence_and_late_output_cannot_restore_sources() {
    let (service, server) = serve().await;
    let lib = Library::open().await;
    external(&lib, true).await;
    let event = lib
        .event("a", "1", Actor::User, "我在看升级的接口稳定性")
        .await;
    assert!(service.extract_next(&lib.db).await.unwrap());
    let id = meaning().key();
    let Fact::Knowledge(k) = lib.document(id).await.fact else {
        panic!()
    };
    assert_eq!(k.current().origin, Origin::Inferred);
    assert_eq!(k.current().validity, Validity::Candidate);
    assert_eq!(k.support_count(), 1);
    assert!(!service.extract_next(&lib.db).await.unwrap());
    let later = lib.event("b", "2", Actor::User, "这次升级接口稳定吗").await;
    server.pause.store(true, Ordering::SeqCst);
    let db = lib.db.clone();
    let worker = service.clone();
    let handle = tokio::spawn(async move { worker.extract_next(&db).await });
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
    assert!(service.extract_next(&lib.db).await.unwrap());
    let Fact::Knowledge(k) = lib.document(id).await.fact else {
        panic!()
    };
    assert_eq!(k.support_count(), 2);
    assert_eq!(k.current().validity, Validity::Active);
    lib.event("d", "4", Actor::User, "不发送的内容").await;
    external(&lib, false).await;
    assert_eq!(
        lib.count("SELECT count(*) AS n FROM analysis_queue").await,
        0
    );
    assert!(!service.extract_next(&lib.db).await.unwrap());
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

    lib.db.bind_analysis(original.scope()).await.unwrap();
    external(&lib, true).await;
    lib.event("before", "1", Actor::User, "先核对接口变化")
        .await;
    let granted = lib.db.settings().await.unwrap();
    assert_eq!(lib.count(queued).await, 1);

    lib.db.bind_analysis(original.scope()).await.unwrap();
    assert_eq!(lib.db.settings().await.unwrap(), granted);
    assert_eq!(lib.count(queued).await, 1);

    lib.db.bind_analysis(replacement.scope()).await.unwrap();
    let fresh = lib.db.settings().await.unwrap();
    assert!(!fresh.values.external_analysis);
    assert_ne!(fresh.version, granted.version);
    assert_eq!(lib.count(queued).await, 0);
    assert!(
        lib.db
            .configure(granted.version, granted.values)
            .await
            .is_err()
    );

    external(&lib, true).await;
    assert!(!replacement.extract_next(&lib.db).await.unwrap());
    assert_eq!(server.calls.load(Ordering::SeqCst), 0);
    lib.db.bind_analysis(other_route.scope()).await.unwrap();
    assert!(!lib.db.settings().await.unwrap().values.external_analysis);
    assert_eq!(
        lib.count("SELECT count(*) AS n FROM records WHERE kind='original'")
            .await,
        1
    );
}
