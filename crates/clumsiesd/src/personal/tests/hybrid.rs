use super::*;
use crate::personal::index::Index;
use clumsies_memory::experience::episode_id;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[tokio::test]
#[ignore = "downloads pinned local models unless cached"]
async fn real_hawdb_hybrid_search_rerank_and_reopen() {
    let lib = Library::open().await;
    let mut config = lib.db.settings().await.unwrap();
    config.values.local_models = true;
    lib.db
        .configure(config.version, config.values)
        .await
        .unwrap();
    let first = lib
        .event(
            "a",
            "1",
            Actor::User,
            "备份大型文件时，用 SHA256 校验和核对完整性。",
        )
        .await;
    lib.event("b", "1", Actor::User, "今天采购咖啡和水果").await;
    let cache = std::env::var_os("CLUMSIES_MODEL_TEST_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| lib._dir.path().join("models"));
    let index = Index::new(lib.db.clone(), cache);
    index.prepare_models().await.unwrap();
    while index.flush().await.unwrap() {}
    let status = index.status().await.unwrap();
    assert!(status.ready && status.models_ready);
    let request = "怎样校验备份文件？";
    let until = Instant::now() + Duration::from_secs(30);
    let result = index
        .search(request.into(), true, true, until)
        .await
        .unwrap();
    assert!(result.iter().any(|r| r.id == episode_id(first.experience)));
    let ranking = index
        .rerank(
            request.into(),
            vec!["下载咖啡图片".into(), "用 SHA256 检查数据完整性".into()],
            until,
        )
        .await
        .unwrap();
    assert!(ranking[1] > ranking[0]);
    drop(index);
    let owner = lib
        .db
        .read(|tx| {
            use crate::personal::store::Fields;
            tx.one("SELECT owner FROM library WHERE singleton=1", &[])?
                .unwrap()
                .id("owner")
        })
        .await
        .unwrap();
    drop(lib.db);
    let db = Store::open(lib._dir.path(), owner).await.unwrap();
    let rebuilt = Index::new(db, lib._dir.path().join("unused"));
    while rebuilt.flush().await.unwrap() {}
    let result = rebuilt
        .search(
            request.into(),
            true,
            false,
            Instant::now() + Duration::from_secs(10),
        )
        .await
        .unwrap();
    assert!(result.iter().any(|r| r.id == episode_id(first.experience)));
}
