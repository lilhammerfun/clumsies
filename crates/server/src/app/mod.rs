//! Assemble the account and synchronization routes.

mod account;
pub(crate) mod auth;
mod error;
mod metrics;
mod sync;
pub(crate) mod telemetry;

pub use account::email::Mail;
use auth::IdentityProvider;
use axum::{
    Router,
    extract::State,
    http::{HeaderValue, StatusCode, header},
    routing::get,
};
use sqlx::PgPool;
use std::sync::Arc;

/// Methods available to clients of this deployment.
#[derive(Clone, Default)]
pub struct SignIn {
    /// Resend credentials and signing key.
    pub mail: Option<Arc<Mail>>,
    /// GitHub OAuth client.
    pub github: Option<Arc<dyn IdentityProvider>>,
    /// Google OpenID Connect client.
    pub google: Option<Arc<dyn IdentityProvider>>,
}

/// Shared dependencies plus the credential capabilities of this database.
#[derive(Clone)]
struct Cloud {
    /// The application pool never runs on behalf of a caller-specified user ID.
    pool: PgPool,
    /// Configured personal sign-in methods.
    methods: SignIn,
    /// Prior Clumsies identities can log into a fresh personal library.
    existing_users: bool,
    /// External identity bindings exist in this deployment.
    existing_identities: bool,
}

/// Initialize just the personal schema and construct an independently runnable router.
/// Existing account tables are read only. No prior content or permissions are loaded.
///
/// # Errors
/// Returns startup errors for database setup or missing sign-in methods.
pub async fn build_app(
    pool: PgPool,
    methods: SignIn,
) -> Result<Router, Box<dyn std::error::Error + Send + Sync>> {
    if methods.mail.is_none() && methods.github.is_none() && methods.google.is_none() {
        return Err("enable a sign-in method".into());
    }
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock(41020001)")
        .execute(&mut *tx)
        .await?;
    sqlx::raw_sql(include_str!("../../migrations/0001_personal.sql"))
        .execute(&mut *tx)
        .await?;
    sqlx::raw_sql(include_str!("../../migrations/0002_signin_outcome.sql"))
        .execute(&mut *tx)
        .await?;
    sqlx::raw_sql(include_str!("../../migrations/0003_saas.sql"))
        .execute(&mut *tx)
        .await?;
    let (users, identities): (bool, bool) = sqlx::query_as(
        "SELECT (SELECT count(*)=3 FROM information_schema.columns
        WHERE table_schema='public' AND table_name='users' AND column_name IN ('user_id','username','status')),
        to_regclass('public.external_identities') IS NOT NULL"
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    let cloud = Cloud {
        pool,
        methods,
        existing_users: users,
        existing_identities: users && identities,
    };
    Ok(telemetry::instrument(
        Router::new()
            .route("/metrics", get(metrics::render))
            .route("/health", get(health))
            .merge(account::router())
            .merge(sync::router())
            .with_state(cloud)
            .layer(axum::middleware::map_response(
                |mut response: axum::response::Response| async move {
                    response
                        .headers_mut()
                        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
                    response.headers_mut().insert(
                        header::REFERRER_POLICY,
                        HeaderValue::from_static("no-referrer"),
                    );
                    response
                },
            )),
    ))
}

/// Readiness includes the actual storage connection.
async fn health(State(cloud): State<Cloud>) -> (StatusCode, axum::Json<serde_json::Value>) {
    let (status, state) = match sqlx::query("SELECT 1").execute(&cloud.pool).await {
        Ok(_) => (StatusCode::OK, "ok"),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    };
    (
        status,
        axum::Json(serde_json::json!({"status":state,"version":env!("CARGO_PKG_VERSION")})),
    )
}
