//! Verify the real password and browser routes against a populated identity
//! database. No tables for membership or prior content are present.

use super::*;
use crate::{AuthError, OidcIdentity, OidcIdentityProvider, SignIn, build_app};
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use clumsies_memory::sync::BrowserSignIn;
use openidconnect::PkceCodeChallenge;
use serde_json::json;
use std::sync::Arc;
use testcontainers::{ImageExt, runners::AsyncRunner};
use testcontainers_modules::postgres::Postgres;
use tower::ServiceExt;

/// Deterministic provider. Both test identities have the same email.
struct Provider;
#[async_trait::async_trait]
impl OidcIdentityProvider for Provider {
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
    ) -> std::result::Result<OidcIdentity, AuthError> {
        assert!(!nonce.is_empty() && verifier.len() >= 43);
        Ok(OidcIdentity {
            issuer: "https://example.org".into(),
            subject: code.into(),
            email: "example@example.org".into(),
            email_verified: true,
            display_name: Some("Tester".into()),
            avatar_url: None,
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
    let start = request(router, "/v1/session/oidc", json!({}), StatusCode::OK).await;
    let flow: BrowserSignIn = serde_json::from_slice(&start).unwrap();
    assert!(!flow.url.contains(&flow.proof));
    let proof = json!({"id":flow.id,"proof":flow.proof});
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
    let path = format!("/api/auth/oidc/callback?state={state}&code={subject}");
    request(router, &path, json!(null), StatusCode::OK).await;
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
    let pass = "existing password for tests";
    sqlx::raw_sql("CREATE TABLE public.users (user_id text PRIMARY KEY,username text,status text);
        CREATE TABLE public.password_credentials(user_id text PRIMARY KEY,password_hash text);
        CREATE TABLE public.external_identities(user_id text,protocol text,issuer text,subject text);
        INSERT INTO public.users VALUES ('u1','existing','active');
        INSERT INTO public.external_identities VALUES ('u1','oidc','https://example.org','known');")
        .execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO public.password_credentials VALUES ('u1',$1)")
        .bind(password::hash(pass.into()).await.unwrap())
        .execute(&pool)
        .await
        .unwrap();
    let router = build_app(
        pool.clone(),
        SignIn {
            passwords: true,
            registration: true,
            provider: Some(Arc::new(Provider)),
        },
    )
    .await
    .unwrap();
    let input = json!({"username":"existing","password":pass});
    request(
        &router,
        "/v1/session/register",
        input.clone(),
        StatusCode::CONFLICT,
    )
    .await;
    let data = request(&router, "/v1/session/login", input.clone(), StatusCode::OK).await;
    let login: Session = serde_json::from_slice(&data).unwrap();
    let oidc = browser(&router, "known").await;
    assert_eq!(oidc.account, login.account);
    let other = browser(&router, "unbound").await;
    assert_ne!(oidc.account, other.account);
    assert_eq!(browser(&router, "unbound").await.account, other.account);
    let closed = build_app(
        pool.clone(),
        SignIn {
            passwords: false,
            registration: false,
            provider: Some(Arc::new(Provider)),
        },
    )
    .await
    .unwrap();
    assert_eq!(browser(&closed, "unbound").await.account, other.account);
    let start = request(&closed, "/v1/session/oidc", json!({}), StatusCode::OK).await;
    let flow: BrowserSignIn = serde_json::from_slice(&start).unwrap();
    let state = flow.url.split_once("state=").unwrap().1;
    let path = format!("/api/auth/oidc/callback?state={state}&code=new");
    let page = request(&closed, &path, json!(null), StatusCode::FORBIDDEN).await;
    assert!(String::from_utf8(page).unwrap().contains("未开放注册"));
    request(
        &closed,
        "/v1/session/redeem",
        json!({"id":flow.id,"proof":"bad"}),
        StatusCode::UNAUTHORIZED,
    )
    .await;
    request(
        &closed,
        "/v1/session/redeem",
        json!({"id":flow.id,"proof":flow.proof}),
        StatusCode::FORBIDDEN,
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
    request(
        &router,
        "/v1/session/login",
        input,
        StatusCode::UNAUTHORIZED,
    )
    .await;
    let request = Request::post("/v1/sync")
        .header("content-type", "application/json")
        .header(AUTHORIZATION, format!("Bearer {}", login.token))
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
