//! Two genuine HawDB files talking to the production Axum router through TCP.
use super::*;
use crate::personal::cloud::Service;
use clumsies_bridge::{api::SourceRequest, library::Availability};
use clumsies_memory::{
    experience::original_id,
    knowledge::{Change, Validity},
    record::Fact,
    sync::{EmailRequest, EmailVerification, Session},
};
use sqlx::PgPool;
use testcontainers::{ImageExt, runners::AsyncRunner};
use testcontainers_modules::postgres::Postgres;

async fn login(
    service: &Service,
    inbox: &mut tokio::sync::mpsc::Receiver<String>,
    email: &str,
) -> Session {
    let challenge = service
        .send(EmailRequest {
            email: email.into(),
        })
        .await
        .unwrap();
    let code = inbox.recv().await.unwrap();
    service
        .verify(EmailVerification {
            id: challenge.id,
            code,
        })
        .await
        .unwrap()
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
    let capture = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (sender, mut inbox) = tokio::sync::mpsc::channel(1);
    let mail = server::Mail::local(capture.local_addr().unwrap().port()).unwrap();
    let delivery = axum::Router::new().route(
        "/emails",
        axum::routing::post(
            move |axum::Json(message): axum::Json<serde_json::Value>| async move {
                let code = message["text"]
                    .as_str()
                    .unwrap()
                    .split(|c: char| !c.is_ascii_digit())
                    .find(|s| s.len() == 6)
                    .unwrap();
                sender.send(code.to_owned()).await.unwrap();
            },
        ),
    );
    let mail_task = tokio::spawn(async move { axum::serve(capture, delivery).await.unwrap() });
    let app = server::build_app(
        pool.clone(),
        server::SignIn {
            mail: Some(std::sync::Arc::new(mail)),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let service = Service::new(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let a = login(&service, &mut inbox, "alice@example.org").await;
    sqlx::query("UPDATE personal.email_sends SET sent_at=now()-interval '2 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    let b = login(&service, &mut inbox, "ALICE@example.org").await;
    let c = login(&service, &mut inbox, "bob@example.org").await;
    mail_task.abort();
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
            .change(
                id,
                doc.version,
                Change::Correct {
                    meaning: Box::new(meaning),
                },
            )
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
    // The replica projects native links without sending an additional
    // index or requiring synchronized originals. Erasure takes the same path.
    originals(&first, false).await;
    originals(&second, false).await;
    let mut local = input(
        "typed",
        "project",
        Actor::User,
        "星河使用 HawDB。王伟开发星河。",
    );
    let project = clumsies_memory::world::Entity::project("星河");
    local.project = Some(project.clone());
    let recorded = first
        .db
        .observe(local, SourceAccess::Host, None)
        .await
        .unwrap();
    sync(&service, &first, &a.token).await;
    sync(&service, &second, &b.token).await;
    let project_id = project.id();
    let related = second
        .db
        .read(move |tx| store::incoming(tx, project_id, &["entity:applies_to"]))
        .await
        .unwrap();
    assert_eq!(related.len(), 2);
    let detail = second.db.detail(recorded.affected[0], 0).await.unwrap();
    assert_eq!(detail.connections[0].item.id, recorded.affected[1]);
    assert_eq!(
        detail.observations.items[0].availability,
        Availability::NotOnDevice
    );
    first
        .db
        .delete(
            recorded.experience,
            first.document(recorded.experience).await.version,
        )
        .await
        .unwrap();
    sync(&service, &first, &a.token).await;
    sync(&service, &second, &b.token).await;
    assert_eq!(
        second
            .count("SELECT count(*) AS n FROM entity_names WHERE entity_kind='project'")
            .await,
        0
    );
    let node = first
        .event(
            "profile",
            "new",
            Actor::User,
            "Glimpse 使用 Tauri。Tauri 的标签是桌面框架。",
        )
        .await;
    let target = clumsies_bridge::library::GraphTarget::Entity {
        id: first.node("Tauri").await,
    };
    sync(&service, &first, &a.token).await;
    sync(&service, &second, &b.token).await;
    let profile = second
        .db
        .graph_neighbors(target, 0)
        .await
        .unwrap()
        .profile
        .unwrap();
    let state = profile.state.unwrap();
    assert_eq!(state.observations, 1);
    assert_eq!(state.last_recalled_at, None);
    assert_eq!(profile.fields.len(), 1);
    assert_eq!(profile.fields[0].memory, node.affected[1]);
    first
        .db
        .delete(
            node.experience,
            first.document(node.experience).await.version,
        )
        .await
        .unwrap();
    sync(&service, &first, &a.token).await;
    sync(&service, &second, &b.token).await;
    let profile = second
        .db
        .graph_neighbors(target, 0)
        .await
        .unwrap()
        .profile
        .unwrap();
    assert!(profile.fields.is_empty() && profile.state.is_none());
    let edge = first
        .event("rename", "initial", Actor::User, "Atlas 使用 Rust。")
        .await
        .affected[0];
    sync(&service, &first, &a.token).await;
    sync(&service, &second, &b.token).await;
    let object = first.node("Atlas").await;
    for (l, label) in [(&first, "Aurora"), (&second, "Echo")] {
        use clumsies_bridge::api::{IdentityAction, IdentityEdit, StatementVersion};
        let version = l.document(edge).await.version;
        l.db.resolve_identity(IdentityEdit {
            from: object,
            action: IdentityAction::Rename {
                name: label.into(),
                kind: None,
            },
            statements: vec![StatementVersion { id: edge, version }],
        })
        .await
        .unwrap();
    }
    sync(&service, &first, &a.token).await;
    sync(&service, &second, &b.token).await;
    sync(&service, &first, &a.token).await;
    for l in [&first, &second] {
        let Fact::Knowledge(k) = l.document(edge).await.fact else {
            panic!()
        };
        assert_eq!(k.current().validity, Validity::NeedsClarification);
        let mut names: Vec<_> = k
            .history()
            .iter()
            .chain([k.current()])
            .filter_map(|r| r.participant(object).map(|p| p.name.as_str()))
            .collect();
        names.sort();
        assert_eq!(names, ["Atlas", "Aurora", "Echo"]);
        assert!(
            l.db.entities("Atlas".into(), 0)
                .await
                .unwrap()
                .items
                .is_empty()
        );
    }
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
