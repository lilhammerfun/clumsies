//! Consent boundaries for new-only setup, optional history and provider changes.
use super::*;
use clumsies_bridge::settings::ExtractionGrant;

#[tokio::test]
async fn removing_one_host_preserves_the_other_hosts_authorized_queue() {
    let lib = Library::open().await;
    let (service, _) = serve().await;
    let mut settings = lib.db.settings().await.unwrap();
    settings.values.hosts.push("second".into());
    lib.db
        .configure(settings.version, settings.values)
        .await
        .unwrap();
    extraction(&lib, Some(&service)).await;
    lib.event("primary", "1", Actor::User, "来自第一个应用")
        .await;
    let mut second = input("other", "2", Actor::User, "来自第二个应用");
    second.source.host = "second".into();
    lib.db
        .observe(second, SourceAccess::Host, None)
        .await
        .unwrap();
    assert_eq!(lib.db.extraction_counts().await.unwrap(), (2, 0));
    let mut settings = lib.db.settings().await.unwrap();
    settings.values.hosts.retain(|s| s != "test");
    let saved = lib
        .db
        .configure(settings.version, settings.values)
        .await
        .unwrap();
    assert_eq!(lib.db.extraction_counts().await.unwrap(), (1, 0));
    let mut last = saved.values;
    last.hosts.clear();
    lib.db.configure(saved.version, last).await.unwrap();
    assert_eq!(lib.db.extraction_counts().await.unwrap(), (0, 0));
}

#[tokio::test]
async fn feedback_is_neither_permission_to_extract_nor_a_prerequisite() {
    let (service, server) = serve().await;
    let lib = Library::open().await;
    external(&lib, true).await;
    lib.event("old", "1", Actor::User, "星河项目的创始人是王蕾。")
        .await;
    assert_eq!(lib.db.extraction_counts().await.unwrap(), (0, 0));
    assert!(!service.extract_next(&lib.db, None).await.unwrap());
    assert_eq!(server.calls.load(Ordering::SeqCst), 0);
    let endpoint = service.extractor.as_ref().unwrap();
    assert!(endpoint.check_model().await.is_err());
    assert!(lib.db.settings().await.unwrap().extraction.is_none());
    server.graph.store(true, Ordering::SeqCst);
    endpoint.check_model().await.unwrap();
    assert!(lib.db.settings().await.unwrap().extraction.is_none());
    assert_eq!(
        lib.count("SELECT count(*) AS n FROM records WHERE kind='knowledge'")
            .await,
        0
    );
    extraction(&lib, Some(&service)).await;
    assert!(lib.db.settings().await.unwrap().values.external_analysis);
    assert!(!service.extract_next(&lib.db, None).await.unwrap());
    external(&lib, false).await;
    let before = server.calls.load(Ordering::SeqCst);
    let receipt = lib
        .event("live", "1", Actor::User, "星河项目的创始人是王蕾。")
        .await;
    assert!(service.extract_next(&lib.db, None).await.unwrap());
    assert_eq!(server.calls.load(Ordering::SeqCst), before + 2);
    let preview = lib.db.preview_history().await.unwrap();
    assert_eq!((preview.conversations, preview.messages), (1, 1));
    lib.db.process_history(preview.snapshot).await.unwrap();
    assert!(lib.db.process_history(preview.snapshot).await.is_err());
    assert_eq!(lib.db.extraction_counts().await.unwrap(), (1, 0));
    assert!(service.extract_next(&lib.db, None).await.unwrap());
    assert_eq!(lib.db.preview_history().await.unwrap().messages, 0);
    let page = lib.db.query(Default::default()).await.unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].support, 2);
    assert_eq!(page.items[0].validity, Some(Validity::Active));
    let Fact::Knowledge(k) = lib.document(page.items[0].id).await.fact else {
        panic!()
    };
    assert!(
        k.current()
            .evidence
            .iter()
            .any(|e| e.experience == receipt.experience)
    );
}

#[tokio::test]
async fn history_is_an_exact_snapshot_of_retained_full_user_messages() {
    let lib = Library::open().await;
    let (service, _) = serve().await;
    let previous = lib.event("old", "1", Actor::User, "核对这两份报告").await;
    lib.event("old", "2", Actor::Assistant, "结果一致").await;
    let mut partial = input("partial", "1", Actor::User, "不完整的记录");
    partial.partial = true;
    lib.db
        .observe(partial, SourceAccess::Host, None)
        .await
        .unwrap();
    let removed = lib.event("removed", "1", Actor::User, "移除这段原文").await;
    lib.db
        .release_originals(
            removed.experience,
            lib.document(removed.experience).await.version,
        )
        .await
        .unwrap();
    let checked = lib.db.history().await.unwrap();
    assert_eq!((checked.conversations, checked.len()), (1, 1));
    lib.event("later", "1", Actor::User, "测试后才出现的对话")
        .await;
    let grant = ExtractionGrant {
        scope: service.extractor.as_ref().unwrap().extraction_scope(),
        credential: None,
        enabled: true,
    };
    let version = lib.db.settings().await.unwrap().version;
    lib.db
        .set_extraction(version, Some(grant), checked)
        .await
        .unwrap();
    assert_eq!(lib.db.extraction_counts().await.unwrap(), (1, 0));
    let preview = lib.db.preview_history().await.unwrap();
    assert_eq!(preview.messages, 1);
    service
        .import(
            &lib.db,
            vec![input("manual", "1", Actor::User, "后来导入的对话")],
        )
        .await
        .unwrap();
    assert_eq!(lib.db.extraction_counts().await.unwrap(), (1, 0));
    assert!(lib.db.process_history(preview.snapshot).await.is_err());
    assert_eq!(lib.db.preview_history().await.unwrap().messages, 2);
    lib.db
        .delete(
            previous.experience,
            lib.document(previous.experience).await.version,
        )
        .await
        .unwrap();
    assert_eq!(lib.db.extraction_counts().await.unwrap(), (0, 0));
    let stale = lib.db.preview_history().await.unwrap();
    let mut settings = lib.db.settings().await.unwrap();
    settings.values.keep_originals = false;
    let paused = lib
        .db
        .configure(settings.version, settings.values)
        .await
        .unwrap();
    assert!(!paused.extraction.unwrap().enabled);
    assert!(lib.db.process_history(stale.snapshot).await.is_err());
    assert!(
        lib.db
            .set_extraction(paused.version, Some(grant), store::History::default())
            .await
            .is_err()
    );
    assert!(!service.extract_next(&lib.db, None).await.unwrap());
}

#[tokio::test]
async fn resuming_the_same_model_for_new_messages_excludes_all_prior_evidence() {
    let lib = Library::open().await;
    let (service, server) = serve().await;
    server.graph.store(true, Ordering::SeqCst);
    extraction(&lib, Some(&service)).await;
    let text = "星河项目的创始人是王蕾。";
    lib.event("completed", "1", Actor::User, text).await;
    assert!(service.extract_next(&lib.db, None).await.unwrap());
    lib.event("pending", "1", Actor::User, text).await;
    assert_eq!(lib.db.extraction_counts().await.unwrap(), (1, 0));

    let prefs = lib.db.settings().await.unwrap();
    let grant = prefs.extraction.unwrap();
    lib.db
        .set_extraction(
            prefs.version,
            Some(ExtractionGrant {
                enabled: false,
                ..grant
            }),
            store::History::default(),
        )
        .await
        .unwrap();
    lib.event("paused", "1", Actor::User, text).await;
    let calls = server.calls.load(Ordering::SeqCst);
    extraction(&lib, Some(&service)).await;
    // Completed queue rows can otherwise supply old messages as related evidence.
    assert_eq!(
        lib.count("SELECT count(*) AS n FROM analysis_queue").await,
        0
    );
    assert!(!service.extract_next(&lib.db, None).await.unwrap());
    assert_eq!(server.calls.load(Ordering::SeqCst), calls);

    lib.event("new", "1", Actor::User, text).await;
    assert!(service.extract_next(&lib.db, None).await.unwrap());
    assert_eq!(server.calls.load(Ordering::SeqCst), calls + 2);
    assert_eq!(lib.db.preview_history().await.unwrap().messages, 3);
}

#[tokio::test]
async fn consent_does_not_follow_a_changed_model_or_endpoint() {
    let lib = Library::open().await;
    let (mut service, server) = serve().await;
    extraction(&lib, Some(&service)).await;
    lib.event("pending", "1", Actor::User, "检查升级前后的差异")
        .await;
    let original = service.extractor.take().unwrap();
    let replacement = crate::personal::analysis::ModelConfig {
        url: original.origin(),
        model: "replacement".into(),
        api_key: String::new(),
        private_http_origin: None,
    }
    .endpoint()
    .unwrap();
    service.extractor = Some(replacement);
    assert!(!service.extract_next(&lib.db, None).await.unwrap());
    assert_eq!(server.calls.load(Ordering::SeqCst), 0);
    assert_eq!(lib.db.extraction_counts().await.unwrap(), (1, 0));
    extraction(&lib, Some(&service)).await;
    assert_eq!(lib.db.extraction_counts().await.unwrap(), (0, 0));
    assert_eq!(lib.db.preview_history().await.unwrap().messages, 1);
}
