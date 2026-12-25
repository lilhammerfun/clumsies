//! Recovery tests use an isolated child, never a real daemon or profile.
//! The child exits without destructors after committing its second event.
use super::*;
use clumsies_bridge::{
    api::SourceRequest,
    library::{Collection, Query},
};
use clumsies_memory::{experience::episode_id, record::Fact};
use std::process::Command;

#[tokio::test]
async fn persistent_libraries_have_an_automatic_checkpoint_owner() {
    let directory = tempfile::tempdir().unwrap();
    let owner = Id::new_v4();
    for _ in 0..2 {
        let store = Store::open(directory.path(), owner).await.unwrap();
        store
            .access(|db| {
                assert!(db.automatic_checkpoint_report()?.is_some());
                Ok(())
            })
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn durable_commit_survives_abrupt_process_exit() {
    const CHILD: &str = "CLUMSIES_TEST_CRASH_CHILD";
    if let Some(path) = std::env::var_os(CHILD) {
        let path = std::path::Path::new(&path);
        let owner = Id::parse_str(&std::fs::read_to_string(path.join("owner")).unwrap()).unwrap();
        let store = Store::open(path, owner).await.unwrap();
        let first = input("restart", "question", Actor::User, "以后比较方案先给我表格");
        store
            .observe(first, SourceAccess::Import, None)
            .await
            .unwrap();
        let second = input(
            "restart",
            "answer",
            Actor::Assistant,
            "这次比较三种存储方案",
        );
        store
            .observe(second, SourceAccess::Import, None)
            .await
            .unwrap();
        std::process::exit(37);
    }
    let directory = tempfile::tempdir().unwrap();
    let owner = Id::new_v4();
    std::fs::write(directory.path().join("owner"), owner.to_string()).unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "personal::tests::persistence::durable_commit_survives_abrupt_process_exit",
            "--nocapture",
        ])
        .env(CHILD, directory.path())
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(37));
    let store = Store::open(directory.path(), owner).await.unwrap();
    let result = store
        .query(Query {
            collection: Collection::Search,
            text: "比较".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(result.items.len(), 2);
    let source = input("restart", "question", Actor::User, "").source;
    let detail = store.detail(source.experience_id(), 0).await.unwrap();
    assert_eq!(detail.observations.items.len(), 2);
    assert_eq!(detail.related.items.len(), 1);
    assert_eq!(
        store
            .source(SourceRequest {
                event: source.id(),
                version: None,
                offset: 0
            })
            .await
            .unwrap()
            .text
            .as_deref(),
        Some("以后比较方案先给我表格")
    );
    let pending = store.sync_status(false, false).await.unwrap();
    assert_eq!(pending.pending, 5);
    store
        .access(|db| {
            db.checkpoint()?;
            Ok(())
        })
        .await
        .unwrap();
    let device = store.device;
    drop(store);
    assert!(matches!(
        Store::open(directory.path(), Id::new_v4()).await,
        Err(Error::Switched)
    ));
    let store = Store::open(directory.path(), owner).await.unwrap();
    assert_eq!(store.device, device);
    let id = episode_id(source.experience_id());
    let episode = store.read(move |tx| store::get(tx, id)).await.unwrap();
    let Fact::Episode(summary) = episode.fact else {
        panic!()
    };
    assert_eq!(summary.action.as_deref(), Some("这次比较三种存储方案"));
    assert!(directory.path().join("personal.hawdb").is_dir());
}

#[tokio::test]
async fn a_restarting_writer_waits_for_the_previous_library_handle() {
    let directory = tempfile::tempdir().unwrap();
    let owner = Id::new_v4();
    let writer = Store::open(directory.path(), owner).await.unwrap();
    let device = writer.device;
    let settings = writer.settings().await.unwrap();

    // Poll both futures in this runtime so a blocking sleep in open would
    // prevent the old writer from ever releasing its lease during the test.
    let (reopened, ()) = tokio::join!(Store::open(directory.path(), owner), async move {
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        drop(writer);
    });
    let reopened = reopened.unwrap();
    assert_eq!(reopened.device, device);
    assert_eq!(reopened.settings().await.unwrap(), settings);
}

#[tokio::test]
async fn a_live_writer_keeps_exclusive_ownership_and_open_is_bounded() {
    let directory = tempfile::tempdir().unwrap();
    let owner = Id::new_v4();
    let writer = Store::open(directory.path(), owner).await.unwrap();
    let waiting = Store::open(directory.path(), owner);
    let result = tokio::time::timeout(std::time::Duration::from_secs(6), waiting)
        .await
        .unwrap();
    assert!(
        matches!(result, Err(Error::Storage(cause)) if matches!(*cause, hawdb::HawDBError::BranchBusy { .. }))
    );
    let settings = writer.settings().await.unwrap();
    drop(writer);
    assert!(matches!(
        Store::open(directory.path(), Id::new_v4()).await,
        Err(Error::Switched)
    ));
    let reopened = Store::open(directory.path(), owner).await.unwrap();
    assert_eq!(reopened.settings().await.unwrap(), settings);
}
