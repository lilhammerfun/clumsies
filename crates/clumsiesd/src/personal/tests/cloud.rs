//! Two genuine HawDB files talking to the production Axum router through TCP.
use super::*;
use crate::personal::cloud::Service;
use clumsies_bridge::{api::SourceRequest, library::Availability};
use clumsies_memory::{
    experience::original_id,
    knowledge::{Change, Validity},
    record::Fact,
    sync::Credentials,
};
use sqlx::PgPool;
use testcontainers::{ImageExt, runners::AsyncRunner};
use testcontainers_modules::postgres::Postgres;

fn login(name: &str) -> Credentials {
    Credentials {
        username: name.into(),
        password: format!("test password for {name}"),
    }
}
async fn originals(lib: &Library, enabled: bool) {
    let mut settings = lib.db.settings().await.unwrap();
    settings.values.sync_originals = enabled;
    lib.db
        .configure(settings.version, settings.values)
        .await
        .unwrap();
}
async fn sync(service: &Service, lib: &Library, token: &str) {
    assert!(service.synchronize(&lib.db, token).await.unwrap());
    assert_eq!(
        lib.db
            .sync_status(
                lib.db.settings().await.unwrap().values.sync_originals,
                false
            )
            .await
            .unwrap()
            .pending,
        0
    );
}

#[tokio::test]
#[ignore = "runs in the PostgreSQL integration suite"]
async fn cloud_round_trip_conflicts_privacy_deletion_and_late_device() {
    let pg = Postgres::default()
        .with_tag("16-alpine")
        .start()
        .await
        .unwrap();
    let host = pg.get_host().await.unwrap();
    let port = pg.get_host_port_ipv4(5432).await.unwrap();
    let pool = PgPool::connect(&format!(
        "postgres://postgres:postgres@{host}:{port}/postgres"
    ))
    .await
    .unwrap();
    let app = server::build_app(
        pool.clone(),
        server::SignIn {
            passwords: true,
            registration: true,
            provider: None,
        },
    )
    .await
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let service = Service::new(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let a = service.authenticate(true, login("alice")).await.unwrap();
    let b = service
        .authenticate(
            false,
            Credentials {
                username: "ALICE".into(),
                ..login("alice")
            },
        )
        .await
        .unwrap();
    let c = service.authenticate(true, login("bob")).await.unwrap();
    assert_eq!(a.account, b.account);
    assert_ne!(a.account, c.account);
    assert_ne!(service.library(a.account), service.library(c.account));
    let first = Library::open().await;
    let second = Library::open().await;
    let other = Library::open().await;
    let text = "以后比较方案先给我表格";
    let note = first.event("one", "1", Actor::User, text).await;
    let id = note.affected[0];
    let source = SourceRequest {
        event: note.event,
        version: None,
        offset: 0,
    };
    sync(&service, &first, &a.token).await;
    sync(&service, &second, &b.token).await;
    sync(&service, &other, &c.token).await;
    assert_eq!(other.count("SELECT count(*) AS n FROM records").await, 0);
    assert_eq!(second.document(id).await, first.document(id).await);
    assert_eq!(
        second.db.source(source.clone()).await.unwrap().availability,
        Availability::NotOnDevice
    );
    let count: i64 =
        sqlx::query_scalar("SELECT count(*) FROM personal.records WHERE kind='original'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 0);

    originals(&first, true).await;
    sync(&service, &first, &a.token).await;
    sync(&service, &second, &b.token).await;
    assert_eq!(
        second.db.source(source.clone()).await.unwrap().availability,
        Availability::NotOnDevice
    );
    originals(&second, true).await;
    sync(&service, &second, &b.token).await;
    assert_eq!(
        second
            .db
            .source(source.clone())
            .await
            .unwrap()
            .text
            .as_deref(),
        Some(text)
    );

    // Two incompatible offline corrections. Neither wall clock wins.
    let doc = first.document(id).await;
    let Fact::Knowledge(k) = &doc.fact else {
        panic!()
    };
    for (device, wording) in [
        (&first, "比较工具时先列成本"),
        (&second, "比较服务时先列风险"),
    ] {
        let mut meaning = k.current().meaning.clone();
        meaning.statement = wording.into();
        device
            .db
            .change(id, doc.version, Change::Correct { meaning })
            .await
            .unwrap();
    }
    sync(&service, &first, &a.token).await;
    sync(&service, &second, &b.token).await;
    sync(&service, &first, &a.token).await;
    let merged = first.document(id).await;
    assert_eq!(merged, second.document(id).await);
    let Fact::Knowledge(k) = merged.fact else {
        panic!()
    };
    assert_eq!(k.current().validity, Validity::NeedsClarification);
    first
        .db
        .change(id, merged.version, Change::Revoke)
        .await
        .unwrap();
    second
        .db
        .change(id, merged.version, Change::Protect { enabled: true })
        .await
        .unwrap();
    sync(&service, &first, &a.token).await;
    sync(&service, &second, &b.token).await;
    assert!(second.document(id).await.fact.revoked());

    // Even a device no longer receiving originals must receive their deletion.
    originals(&second, false).await;
    first
        .db
        .release_originals(
            note.experience,
            first.document(note.experience).await.version,
        )
        .await
        .unwrap();
    sync(&service, &first, &a.token).await;
    assert_eq!(
        first
            .db
            .sync_status(true, false)
            .await
            .unwrap()
            .pending_devices,
        1
    );
    sync(&service, &second, &b.token).await;
    assert!(
        second
            .document(original_id(note.event))
            .await
            .fact
            .deleted()
    );
    assert_eq!(
        second.db.source(source).await.unwrap().availability,
        Availability::Discarded
    );

    // The offline agent added a child the deleting device never saw.
    let late = second
        .event("one", "2", Actor::Assistant, "late private response")
        .await;
    assert_eq!(late.experience, note.experience);
    first
        .db
        .delete(
            note.experience,
            first.document(note.experience).await.version,
        )
        .await
        .unwrap();
    sync(&service, &first, &a.token).await;
    sync(&service, &second, &b.token).await;
    sync(&service, &first, &a.token).await;
    assert_eq!(
        first
            .db
            .sync_status(true, false)
            .await
            .unwrap()
            .pending_devices,
        0
    );
    for lib in [&first, &second] {
        assert!(lib.document(note.experience).await.fact.deleted());
        assert!(lib.document(late.event).await.fact.deleted());
        assert_eq!(
            lib.count(
                "SELECT count(*) AS n FROM records WHERE deleted=false AND parent IS NOT NULL"
            )
            .await,
            0
        );
    }
    let unpurged: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM personal.records
         WHERE account=$1 AND NOT erased AND (parent IS NOT NULL OR $2=ANY(sources))",
    )
    .bind(a.account)
    .bind(note.experience)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unpurged, 0);
    service.logout(&a.token).await.unwrap();
    assert_eq!(
        service
            .synchronize(&first.db, &a.token)
            .await
            .unwrap_err()
            .problem()
            .code,
        "unauthorized"
    );
    sync(&service, &second, &b.token).await;
    task.abort();
}
