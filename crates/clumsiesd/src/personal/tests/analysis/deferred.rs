//! Exercise the same foreground commit and deferred job as the agent hook.
use super::*;
use crate::personal::analysis::Pending;
use clumsies_memory::{experience::episode_id, feedback::Assessment};

async fn next(l: &Library) -> Pending {
    tokio::time::timeout(Duration::from_secs(1), l.db.reviews.next())
        .await
        .unwrap()
        .unwrap()
}

async fn observe(l: &Library, service: &Services, reply: ObservationInput) -> Receipt {
    service
        .observe(&l.db, reply, SourceAccess::Host, Duration::from_millis(75))
        .await
        .unwrap()
}

async fn exchange(l: &Library, session: &str, reply: &str) -> ObservationInput {
    l.event(session, "1", Actor::User, "比较两个升级方案").await;
    let action = l
        .event(session, "2", Actor::Assistant, "升级需要五分钟")
        .await;
    let mut input = input(session, "3", Actor::User, reply);
    input.response_to = Some(action.event);
    input
}

#[tokio::test]
async fn background_reviews_only_enqueue_live_replies_even_when_an_import_retries() {
    let (service, server) = serve().await;
    let service = service.with_background_judge();
    let l = Library::open().await;
    external(&l, true).await;
    let imported = exchange(&l, "imported", "还差维护成本").await;
    service.import(&l.db, vec![imported]).await.unwrap();
    let retry = exchange(&l, "retry", "还差升级时间").await;
    service
        .observe(
            &l.db,
            retry,
            SourceAccess::Import,
            Duration::from_millis(120),
        )
        .await
        .unwrap();
    let live = exchange(&l, "live", "还差安装说明").await;
    let receipt = observe(&l, &service, live).await;
    service.review(&l.db, next(&l).await).await.unwrap();
    let Fact::Observation(event) = l.document(receipt.event).await.fact else {
        panic!()
    };
    assert!(event.feedback.iter().any(|f| f.judge == Judge::SystemOne));
    assert!(server.calls.load(Ordering::SeqCst) > 0);
}

#[tokio::test]
async fn review_enriches_attention_without_changing_the_turn_or_creating_evidence() {
    let (service, server) = serve().await;
    let service = service.with_background_judge();
    let l = Library::open().await;
    external(&l, true).await;
    let reply = exchange(&l, "review", "我在意的是别的方面").await;
    let first = observe(&l, &service, reply.clone()).await;
    assert_eq!(server.calls.load(Ordering::SeqCst), 0);
    assert_eq!(first.response, Response::Normal);
    let job = next(&l).await;
    let episode = episode_id(first.experience);
    let Fact::Episode(before) = l.document(episode).await.fact else {
        panic!()
    };
    let original = l.document(first.event).await;
    assert!(service.review(&l.db, job).await.unwrap());
    let updated = l.document(first.event).await;
    assert_ne!(updated.version, original.version);
    updated.validate().unwrap();
    let merged = original.reconcile(&updated, updated.changed_at).unwrap();
    let Fact::Observation(ref reconciled) = merged.fact else {
        panic!()
    };
    assert!(reconciled.late_rejection);
    assert_eq!(reconciled.response(), first.response);
    let mut forged = original.clone();
    let Fact::Observation(ref mut edit) = forged.fact else {
        panic!()
    };
    edit.late_rejection = true;
    assert!(forged.validate().is_err());
    let Fact::Observation(event) = updated.fact else {
        panic!()
    };
    assert_eq!(event.feedback[0].judge, Judge::SystemOne);
    assert_eq!(event.feedback[0].assessment, Assessment::Rejected);
    assert_eq!(event.feedback[0].action, reply.response_to);
    assert_eq!(event.response(), first.response);
    assert_eq!(event.experience, first.experience);
    let Fact::Episode(after) = l.document(episode).await.fact else {
        panic!()
    };
    assert!(after.retention.strength > before.retention.strength);
    assert_eq!(before.sources, after.sources);
    assert_eq!(
        before.retention.half_life_days,
        after.retention.half_life_days
    );
    let duplicate = observe(&l, &service, reply).await;
    assert!(duplicate.duplicate);
    assert_eq!(duplicate.response, first.response);
    assert!(!service.review(&l.db, job).await.unwrap());
    assert_eq!(server.calls.load(Ordering::SeqCst), 1);
    assert_eq!(l.count("SELECT count(*) AS n FROM analysis_queue q JOIN records r ON q.event_id=r.id WHERE q.version<>r.version").await, 0);
}

#[tokio::test]
async fn saturated_queue_and_truncated_review_keep_local_decisions_without_resending() {
    let (service, server) = serve().await;
    let service = service.with_background_judge();
    let l = Library::open().await;
    external(&l, true).await;
    // Hold back the consumer for a burst of independent turns.
    let mut saved = Vec::new();
    for i in 0..17 {
        let reply = exchange(&l, &format!("burst-{i}"), "你又漏了维护成本").await;
        let receipt =
            tokio::time::timeout(Duration::from_secs(3), observe(&l, &service, reply.clone()))
                .await
                .expect("full review queue blocked the caller");
        assert_eq!(receipt.response, Response::Expand);
        saved.push((reply, l.document(receipt.event).await));
    }
    assert_eq!(server.calls.load(Ordering::SeqCst), 0);
    server.truncate_next.store(true, Ordering::SeqCst);
    assert!(matches!(
        service.review(&l.db, next(&l).await).await,
        Err(Error::Integrity)
    ));
    for (_, doc) in &saved[1..16] {
        assert!(service.review(&l.db, next(&l).await).await.unwrap());
        assert_ne!(l.document(doc.id).await.version, doc.version);
    }
    for (reply, doc) in [&saved[0], &saved[16]] {
        assert_eq!(l.document(doc.id).await.version, doc.version);
        let replay = observe(&l, &service, reply.clone()).await;
        assert!(replay.duplicate);
        assert_eq!(replay.response, Response::Expand);
    }
    assert!(
        tokio::time::timeout(Duration::from_millis(20), l.db.reviews.next())
            .await
            .is_err()
    );
    assert_eq!(server.calls.load(Ordering::SeqCst), 16);
}

#[tokio::test]
async fn no_review_without_consent_or_complete_sources_or_after_explicit_instructions() {
    let (service, server) = serve().await;
    let service = service.with_background_judge();
    let l = Library::open().await;
    let private = exchange(&l, "private", "这一点有些奇怪").await;
    observe(&l, &service, private).await;
    external(&l, true).await;
    for (session, text) in [
        ("stop", "停止实验"),
        ("fix", "你理解反了"),
        ("change", "你这样不如先选tauri"),
    ] {
        let reply = exchange(&l, session, text).await;
        observe(&l, &service, reply).await;
    }
    let mut partial = exchange(&l, "partial", "只收到一部分").await;
    partial.partial = true;
    observe(&l, &service, partial).await;
    assert!(
        tokio::time::timeout(Duration::from_millis(20), l.db.reviews.next())
            .await
            .is_err()
    );
    let erased = exchange(&l, "erased", "这和我说的不一样").await;
    let saved = observe(&l, &service, erased).await;
    let job = next(&l).await;
    let root = l.document(saved.experience).await;
    l.db.release_originals(root.id, root.version).await.unwrap();
    assert!(!service.review(&l.db, job).await.unwrap());
    let revoked = exchange(&l, "revoke", "我看不出来差别").await;
    observe(&l, &service, revoked).await;
    let job = next(&l).await;
    external(&l, false).await;
    external(&l, true).await;
    assert!(!service.review(&l.db, job).await.unwrap());
    assert_eq!(server.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn inline_review_also_stops_before_sending_a_second_fragment_on_revocation() {
    let (service, server) = serve().await;
    let l = Library::open().await;
    external(&l, true).await;
    let input = exchange(&l, "inline", "我不太清楚。先说说费用。").await;
    server.pause.store(true, Ordering::SeqCst);
    let db = l.db.clone();
    let worker = tokio::spawn(async move {
        service
            .observe(&db, input, SourceAccess::Host, Duration::from_secs(3))
            .await
    });
    tokio::time::timeout(Duration::from_secs(2), server.started.notified())
        .await
        .unwrap();
    external(&l, false).await;
    server.resume.notify_one();
    let receipt = worker.await.unwrap().unwrap();
    assert_eq!(receipt.response, Response::Normal);
    assert!(
        receipt
            .feedback
            .iter()
            .all(|part| part.judge == Judge::Local)
    );
    assert_eq!(server.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn consent_is_rechecked_between_fragments_and_before_committing() {
    for text in ["我不太清楚。先说说费用。", "我在意别的方面"] {
        let (service, server) = serve().await;
        let service = service.with_background_judge();
        let l = Library::open().await;
        external(&l, true).await;
        let reply = exchange(&l, "paused", text).await;
        let receipt = observe(&l, &service, reply).await;
        let before = l.document(receipt.event).await;
        let job = next(&l).await;
        server.pause.store(true, Ordering::SeqCst);
        let db = l.db.clone();
        let worker = tokio::spawn(async move { service.review(&db, job).await });
        tokio::time::timeout(Duration::from_secs(2), server.started.notified())
            .await
            .unwrap();
        external(&l, false).await;
        server.pause.store(false, Ordering::SeqCst);
        server.resume.notify_one();
        assert!(matches!(
            worker.await.unwrap(),
            Ok(false) | Err(Error::Denied)
        ));
        assert_eq!(server.calls.load(Ordering::SeqCst), 1);
        assert_eq!(l.document(receipt.event).await.version, before.version);
    }
}

#[tokio::test]
async fn a_late_model_cannot_reverse_local_approval_or_suppress_a_local_rejection() {
    let (service, server) = serve().await;
    let service = service.with_background_judge();
    let l = Library::open().await;
    external(&l, true).await;
    for (session, text, mode) in [
        ("approve", "这就对了", Response::Normal),
        ("reject", "你还是没抓住重点", Response::Expand),
    ] {
        server
            .uncertain
            .store(mode == Response::Expand, Ordering::SeqCst);
        let input = exchange(&l, session, text).await;
        let receipt = observe(&l, &service, input).await;
        assert_eq!(receipt.response, mode);
        let _ = service.review(&l.db, next(&l).await).await.unwrap();
        let Fact::Observation(o) = l.document(receipt.event).await.fact else {
            panic!()
        };
        assert_eq!(o.response(), mode);
        assert!(o.feedback.iter().all(|f| f.judge == Judge::Local));
    }
}
