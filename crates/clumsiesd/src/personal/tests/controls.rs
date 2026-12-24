use super::*;
use clumsies_bridge::{
    api::SourceRequest,
    library::{Availability, Collection, Query},
};
use clumsies_memory::{
    RuleError,
    experience::{episode_id, original_id},
    knowledge::{Change, Validity},
    record::Fact,
};

#[tokio::test]
async fn correction_scope_revocation_and_revision_history_are_visible_both_ways() {
    let lib = Library::open().await;
    let note = lib
        .event("s", "1", Actor::User, "以后比较方案先给我表格")
        .await;
    let id = note.affected[0];
    let entry = lib.db.detail(id, 0).await.unwrap();
    let version = entry.document.version;
    let Fact::Knowledge(k) = entry.document.fact else {
        panic!()
    };
    let mut meaning = k.current().meaning.clone();
    assert_eq!(entry.related.items[0].item.id, note.experience);
    assert_eq!(entry.observations.items[0].id, note.event);
    assert_eq!(
        lib.db
            .detail(note.experience, 0)
            .await
            .unwrap()
            .related
            .items[0]
            .item
            .id,
        id
    );
    meaning.scope = "仅限这次讨论".into();
    let v = lib
        .db
        .change(
            id,
            version,
            Change::Correct {
                meaning: Box::new(meaning),
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        lib.db.change(id, version, Change::Revoke).await,
        Err(Error::Rule(RuleError::StaleRevision))
    ));
    let Fact::Knowledge(current) = lib.document(id).await.fact else {
        panic!()
    };
    assert_eq!(current.history().len(), 1);
    assert!(!current.applies("比较方案"));
    let profile = Query {
        collection: Collection::Portrait,
        ..Default::default()
    };
    assert!(lib.db.query(profile).await.unwrap().items.is_empty());
    assert!(lib.db.query(Query::default()).await.unwrap().items[0].only_here);
    let paused = lib.db.change(id, v, Change::Revoke).await.unwrap();
    assert!(
        lib.db
            .query(Query::default())
            .await
            .unwrap()
            .items
            .is_empty()
    );
    let q = Query {
        collection: Collection::Revoked,
        ..Default::default()
    };
    assert_eq!(
        lib.db.query(q).await.unwrap().items[0].validity,
        Some(Validity::Revoked)
    );
    lib.db.change(id, paused, Change::Resume).await.unwrap();
    let q = Query {
        collection: Collection::Search,
        text: "表格".into(),
        ..Default::default()
    };
    assert_eq!(lib.db.query(q).await.unwrap().items.len(), 2);
}

#[tokio::test]
async fn original_pages_preserve_unicode_and_releasing_one_layer_leaves_the_summary() {
    let lib = Library::open().await;
    let input = "备份❤️导出\n".repeat(2000);
    let note = lib.event("s", "1", Actor::User, &input).await;
    let mut request = SourceRequest {
        event: note.event,
        version: None,
        offset: 0,
    };
    let mut text = String::new();
    loop {
        let page = lib.db.source(request.clone()).await.unwrap();
        assert_eq!(page.availability, Availability::Full);
        text.push_str(&page.text.unwrap());
        let Some(offset) = page.next else {
            break;
        };
        request.version = page.version;
        request.offset = offset;
    }
    assert_eq!(text, input);
    let root = lib.document(note.experience).await;
    assert_eq!(
        lib.db
            .release_originals(root.id, root.version)
            .await
            .unwrap(),
        1
    );
    assert!(lib.document(original_id(note.event)).await.fact.deleted());
    assert!(!lib.document(episode_id(root.id)).await.fact.deleted());
    let page = lib.db.source(request).await.unwrap();
    assert_eq!(page.availability, Availability::Discarded);
    assert!(page.text.is_none());
}

#[tokio::test]
async fn erasure_cascades_and_late_imports_do_not_restore_data() {
    let lib = Library::open().await;
    let first = lib.event("s", "1", Actor::User, "对比方案请列表格").await;
    let next = lib.event("t", "1", Actor::User, "对比方案请列表格").await;
    let id = first.affected[0];
    let root = lib.document(first.experience).await;
    lib.db.delete(root.id, root.version).await.unwrap();
    for erased in [
        first.event,
        original_id(first.event),
        root.id,
        episode_id(root.id),
    ] {
        assert!(lib.document(erased).await.fact.deleted());
    }
    let Fact::Knowledge(k) = lib.document(id).await.fact else {
        panic!()
    };
    assert_eq!(k.current().validity, Validity::Candidate);
    assert_eq!(k.support_count(), 1);
    assert_eq!(k.current().evidence[0].experience, next.experience);
    let retry = input("s", "1", Actor::User, "对比方案请列表格");
    assert!(matches!(
        lib.db.observe(retry, SourceAccess::Import, None).await,
        Err(Error::Rule(RuleError::SourceUnavailable))
    ));
    let remaining = lib.document(next.experience).await;
    lib.db
        .delete(remaining.id, remaining.version)
        .await
        .unwrap();
    assert!(lib.document(id).await.fact.deleted());
    assert!(
        lib.db
            .read(|tx| store::keywords(tx, "表格", 10))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        lib.db
            .read(move |tx| store::incoming(tx, next.experience, &[]))
            .await
            .unwrap()
            .is_empty()
    );
}
