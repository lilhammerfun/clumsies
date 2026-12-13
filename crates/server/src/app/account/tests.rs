//! Verify the email and browser routes against a populated identity
//! database. No tables for membership or prior content are present.

use super::*;
use crate::{AuthError, IdentityProvider, SignIn, VerifiedIdentity, build_app};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use clumsies_memory::sync::BrowserSignIn;
use openidconnect::PkceCodeChallenge;
use serde_json::json;
use sqlx::PgPool;
use std::sync::Arc;
use testcontainers::{ImageExt, runners::AsyncRunner};
use testcontainers_modules::postgres::Postgres;
use tower::ServiceExt;

/// Deterministic provider. Both test identities have the same display name.
struct Provider;
#[async_trait::async_trait]
impl IdentityProvider for Provider {
    fn authorization_url(
        &self,
        state: &str,
        _: &str,
        _: PkceCodeChallenge,
        _: Option<&str>,
    ) -> std::result::Result<String, AuthError> {
        Ok(format!("https://example.org/authorize?state={state}"))
    }
    async fn exchange_code(
        &self,
        code: &str,
        nonce: &str,
        verifier: &str,
    ) -> std::result::Result<VerifiedIdentity, AuthError> {
        assert!(!nonce.is_empty() && verifier.len() >= 43);
        Ok(VerifiedIdentity {
            issuer: "https://example.org".into(),
            subject: code.into(),
            display_name: Some("@Tester".into()),
        })
    }
}

/// Exercise request parsing and redaction in the actual router.
async fn request(
    router: &Router,
    path: &str,
    body: serde_json::Value,
    status: StatusCode,
) -> Vec<u8> {
    let request = Request::builder()
        .method(if path.contains("callback") {
            "GET"
        } else {
            "POST"
        })
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), status, "{path}");
    assert_eq!(response.headers()["cache-control"], "no-store");
    to_bytes(response.into_body(), 16384)
        .await
        .unwrap()
        .to_vec()
}

/// Confirm desktop proof, browser callback and single-use responses.
async fn browser(router: &Router, subject: &str) -> Session {
    let start = request(
        router,
        "/v1/session/browser",
        json!({"provider":"google","port":51234}),
        StatusCode::OK,
    )
    .await;
    let flow: BrowserSignIn = serde_json::from_slice(&start).unwrap();
    assert!(!flow.url.contains(&flow.proof));
    let mut proof = json!({"id":flow.id,"proof":flow.proof});
    request(
        router,
        "/v1/session/redeem",
        proof.clone(),
        StatusCode::ACCEPTED,
    )
    .await;
    request(
        router,
        "/v1/session/redeem",
        json!({"id":flow.id,"proof":"not-mine"}),
        StatusCode::UNAUTHORIZED,
    )
    .await;
    let state = flow.url.split_once("state=").unwrap().1;
    let path = format!("/api/auth/google/callback?state={state}&code={subject}");
    request(
        router,
        &path.replace("/google/", "/github/"),
        json!(null),
        StatusCode::UNAUTHORIZED,
    )
    .await;
    let callback = router
        .clone()
        .oneshot(Request::get(&path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(callback.status(), StatusCode::SEE_OTHER);
    let location = callback.headers()["location"].to_str().unwrap();
    assert!(location.starts_with(&format!(
        "http://127.0.0.1:51234/clumsies/{}?receipt=",
        flow.id
    )));
    request(
        router,
        "/v1/session/redeem",
        proof.clone(),
        StatusCode::ACCEPTED,
    )
    .await;
    proof["receipt"] = json!("incorrect");
    request(
        router,
        "/v1/session/redeem",
        proof.clone(),
        StatusCode::UNAUTHORIZED,
    )
    .await;
    proof["receipt"] = json!(location.split_once("receipt=").unwrap().1);
    request(router, &path, json!(null), StatusCode::UNAUTHORIZED).await;
    let data = request(router, "/v1/session/redeem", proof.clone(), StatusCode::OK).await;
    request(
        router,
        "/v1/session/redeem",
        proof,
        StatusCode::UNAUTHORIZED,
    )
    .await;
    serde_json::from_slice(&data).unwrap()
}

/// Signing in by a previously verified identity creates just an empty library.
#[tokio::test]
#[ignore = "runs in the PostgreSQL integration suite"]
async fn previous_account_is_not_a_content_migration_or_an_email_merge() {
    let db = Postgres::default()
        .with_tag("16-alpine")
        .start()
        .await
        .unwrap();
    let host = db.get_host().await.unwrap();
    let port = db.get_host_port_ipv4(5432).await.unwrap();
    let pool = PgPool::connect(&format!(
        "postgres://postgres:postgres@{host}:{port}/postgres"
    ))
    .await
    .unwrap();
    sqlx::raw_sql("CREATE TABLE public.users (user_id text PRIMARY KEY,username text,status text);
        CREATE TABLE public.external_identities(user_id text,protocol text,issuer text,subject text);
        INSERT INTO public.users VALUES ('u1','existing','active');
        INSERT INTO public.external_identities VALUES ('u1','oidc','https://example.org','known');")
        .execute(&pool).await.unwrap();
    let router = build_app(
        pool.clone(),
        SignIn {
            google: Some(Arc::new(Provider)),
            github: Some(Arc::new(Provider)),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    for path in [
        "/v1/session/register",
        "/v1/session/login",
        "/v1/session/oidc",
    ] {
        request(&router, path, json!({}), StatusCode::NOT_FOUND).await;
    }
    let oidc = browser(&router, "known").await;
    assert_eq!(oidc.username, "existing");
    let other = browser(&router, "unbound").await;
    assert_ne!(oidc.account, other.account);
    assert_eq!(other.username, "@Tester");
    assert_eq!(browser(&router, "unbound").await.account, other.account);
    let start = request(
        &router,
        "/v1/session/browser",
        json!({"provider":"google","port":51111}),
        StatusCode::OK,
    )
    .await;
    let flow: BrowserSignIn = serde_json::from_slice(&start).unwrap();
    let state = flow.url.split_once("state=").unwrap().1;
    let path = format!("/api/auth/google/callback?state={state}&error=access_denied");
    request(&router, &path, json!(null), StatusCode::UNAUTHORIZED).await;
    request(
        &router,
        "/v1/session/redeem",
        json!({"id":flow.id,"proof":flow.proof}),
        StatusCode::UNAUTHORIZED,
    )
    .await;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM personal.records")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    sqlx::query("UPDATE public.users SET status='disabled'")
        .execute(&pool)
        .await
        .unwrap();
    let request = Request::post("/v1/sync")
        .header("content-type", "application/json")
        .header(AUTHORIZATION, format!("Bearer {}", oidc.token))
        .body(Body::from(
            json!({"device":Id::new_v4(),"cursor":0,"include_originals":false,"changes":[]})
                .to_string(),
        ))
        .unwrap();
    assert_eq!(
        router.oneshot(request).await.unwrap().status(),
        StatusCode::UNAUTHORIZED
    );
}

/// Exercise real JSON, transport, PostgreSQL locking, replay and resend limits.
#[tokio::test]
#[ignore = "runs in the PostgreSQL integration suite"]
async fn email_only_registers_after_verification() {
    let db = Postgres::default()
        .with_tag("16-alpine")
        .start()
        .await
        .unwrap();
    let pool = PgPool::connect(&format!(
        "postgres://postgres:postgres@{}:{}/postgres",
        db.get_host().await.unwrap(),
        db.get_host_port_ipv4(5432).await.unwrap()
    ))
    .await
    .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mail = email::Mail::local(listener.local_addr().unwrap().port()).unwrap();
    let (sender, mut inbox) = tokio::sync::mpsc::channel(10);
    let capture = Router::new().route(
        "/emails",
        post(
            move |headers: HeaderMap, Json(body): Json<serde_json::Value>| async move {
                assert_eq!(headers[AUTHORIZATION], "Bearer local");
                if body["to"][0] == "fail@example.org" {
                    return StatusCode::BAD_GATEWAY;
                }
                assert_eq!(body["to"], json!(["a+test@example.org"]));
                let code = body["text"]
                    .as_str()
                    .unwrap()
                    .split(|c: char| !c.is_ascii_digit())
                    .find(|s| s.len() == 6)
                    .unwrap();
                sender.send(code.to_owned()).await.unwrap();
                StatusCode::OK
            },
        ),
    );
    let task = tokio::spawn(async move { axum::serve(listener, capture).await.unwrap() });
    let router = build_app(
        pool.clone(),
        SignIn {
            mail: Some(Arc::new(mail)),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let send = "/v1/session/email/send";
    let verify = "/v1/session/email/verify";
    let email = json!({"email":" A+Test@EXAMPLE.org "});
    request(
        &router,
        send,
        json!({"email":"a@a.com,b@b.com"}),
        StatusCode::BAD_REQUEST,
    )
    .await;
    request(
        &router,
        send,
        json!({"email":"fail@example.org"}),
        StatusCode::SERVICE_UNAVAILABLE,
    )
    .await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM personal.email_codes")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    for round in 0..5 {
        sqlx::query("UPDATE personal.email_sends SET sent_at=sent_at-interval '2 minutes'")
            .execute(&pool)
            .await
            .unwrap();
        let sent = request(&router, send, email.clone(), StatusCode::OK).await;
        let challenge: clumsies_memory::sync::EmailChallenge =
            serde_json::from_slice(&sent).unwrap();
        let code = inbox.recv().await.unwrap();
        let payload = json!({"id":challenge.id,"code":code});
        let wrong = json!({"id":challenge.id,"code":if code=="123456"{"654321"}else{"123456"}});
        request(&router, send, email.clone(), StatusCode::TOO_MANY_REQUESTS).await;
        if round == 0 {
            for _ in 0..5 {
                request(&router, verify, wrong.clone(), StatusCode::UNAUTHORIZED).await;
            }
            request(&router, verify, payload, StatusCode::UNAUTHORIZED).await;
        } else if round == 1 {
            sqlx::query("UPDATE personal.email_codes SET expires_at=now()")
                .execute(&pool)
                .await
                .unwrap();
            request(&router, verify, payload, StatusCode::UNAUTHORIZED).await;
        } else if round == 2 {
            assert_eq!(
                sqlx::query_scalar::<_, i64>("SELECT count(*) FROM personal.accounts")
                    .fetch_one(&pool)
                    .await
                    .unwrap(),
                0
            );
            let session: Session = serde_json::from_slice(
                &request(&router, verify, payload.clone(), StatusCode::OK).await,
            )
            .unwrap();
            assert_eq!(session.username, "a+test@example.org");
            request(&router, verify, payload, StatusCode::UNAUTHORIZED).await;
        }
    }
    sqlx::query("UPDATE personal.email_sends SET sent_at=sent_at-interval '2 minutes'")
        .execute(&pool)
        .await
        .unwrap();
    request(&router, send, email, StatusCode::TOO_MANY_REQUESTS).await;
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM personal.sessions")
            .fetch_one(&pool)
            .await
            .unwrap(),
        1
    );
    task.abort();
}
