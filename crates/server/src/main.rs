//! Personal Clumsies cloud process. Environment configuration is read here.

use server::{DiscoveredOidcProvider, SignIn, build_app};
use sqlx::postgres::PgPoolOptions;
use std::{env, net::SocketAddr, sync::Arc, time::Duration};
use tokio::{net::TcpListener, signal};

/// Startup errors never include the value of a secret.
type StartupResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Parse switches explicitly. Invalid configuration must not enable new users.
///
/// # Errors
/// Rejects non-boolean values and malformed environment variables.
fn enabled(name: &str, default: bool) -> StartupResult<bool> {
    match env::var(name).as_deref() {
        Ok("1" | "true") => Ok(true),
        Ok("0" | "false") => Ok(false),
        Err(env::VarError::NotPresent) => Ok(default),
        _ => Err(format!("invalid switch {name}").into()),
    }
}

/// Bind only after storage and authentication have started successfully.
///
/// # Errors
/// Reports missing configuration, initialization, binding or listener failures.
#[tokio::main]
async fn main() -> StartupResult<()> {
    server::init()?;
    let address: SocketAddr = env::var("CLUMSIES_SERVER_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8080".into())
        .parse()?;
    let mut methods = SignIn {
        passwords: enabled("CLUMSIES_PASSWORD_LOGIN_ENABLED", true)?,
        registration: enabled("CLUMSIES_REGISTRATION_ENABLED", address.ip().is_loopback())?,
        provider: None,
    };
    if let Some(issuer) = env::var("CLUMSIES_OIDC_ISSUER")
        .ok()
        .filter(|s| !s.is_empty())
    {
        let origin = env::var("CLUMSIES_PUBLIC_ORIGIN")?;
        let callback = format!("{}/api/auth/oidc/callback", origin.trim_end_matches('/'));
        let provider = DiscoveredOidcProvider::discover(
            &issuer,
            env::var("CLUMSIES_OIDC_CLIENT_ID")?,
            env::var("CLUMSIES_OIDC_CLIENT_SECRET")?,
            callback,
        )
        .await?;
        methods.provider = Some(Arc::new(provider));
    }
    let url = env::var("DATABASE_URL").map_err(|_| "DATABASE_URL is required")?;
    let pool = PgPoolOptions::new()
        .max_connections(12)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&url)
        .await
        .map_err(|_| "cannot connect to PostgreSQL")?;
    let router = build_app(pool.clone(), methods).await?;
    let listener = TcpListener::bind(address).await?;
    tracing::info!(listen=%listener.local_addr()?,"personal cloud ready");
    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown())
        .await?;
    pool.close().await;
    Ok(())
}

/// Stop accepting requests and let in-flight exchanges finish.
async fn shutdown() {
    #[cfg(unix)]
    if let Ok(mut terminate) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
        tokio::select! { _=signal::ctrl_c()=>(),_=terminate.recv()=>() }
        return;
    }
    let _ = signal::ctrl_c().await;
}
