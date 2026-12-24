//! Personal Clumsies cloud process. Environment configuration is read here.

use server::{DiscoveredOidcProvider, GitHub, Mail, SignIn, build_app};
use sqlx::postgres::PgPoolOptions;
use std::{env, net::SocketAddr, sync::Arc, time::Duration};
use tokio::{net::TcpListener, signal};

/// Startup errors never include the value of a secret.
type StartupResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Treat optional blank Compose settings as absent.
fn setting(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/// Require complete configuration for every enabled method.
///
/// # Errors
/// Reports the missing variable by name only.
fn required(key: &str) -> StartupResult<String> {
    setting(key).ok_or_else(|| format!("{key} is required").into())
}

/// Only an explicitly local service can use the isolated test adapters.
///
/// # Errors
/// Rejects overrides on a public listener or invalid local port numbers.
fn local_port(key: &str, local: bool) -> StartupResult<Option<u16>> {
    let Some(value) = setting(key) else {
        return Ok(None);
    };
    if !local {
        return Err(format!("{key} requires a loopback origin and listener").into());
    }
    Ok(Some(value.parse()?))
}

/// Configure the hosted methods. Test credentials never replace a real provider.
///
/// # Errors
/// Rejects incomplete or unsafe configuration before starting the listener.
async fn sign_in(address: SocketAddr) -> StartupResult<SignIn> {
    let origin =
        setting("CLUMSIES_PUBLIC_ORIGIN").unwrap_or_else(|| "https://app.clumsies.ai".into());
    let url = url::Url::parse(&origin)?;
    let local = address.ip().is_loopback() && url.host_str() == Some("127.0.0.1");
    if !(url.scheme() == "https" || (local && url.scheme() == "http"))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("invalid CLUMSIES_PUBLIC_ORIGIN".into());
    }
    let origin = url.origin().ascii_serialization();
    let mut methods = SignIn::default();
    if let Some(port) = local_port("CLUMSIES_DEV_MAIL_PORT", local)? {
        if setting("RESEND_API_KEY").is_some() {
            return Err("remove RESEND_API_KEY for local capture".into());
        }
        methods.mail = Some(Arc::new(Mail::local(port)?));
    } else if [
        "RESEND_API_KEY",
        "CLUMSIES_EMAIL_FROM",
        "CLUMSIES_EMAIL_CODE_SECRET",
    ]
    .iter()
    .any(|key| setting(key).is_some())
    {
        methods.mail = Some(Arc::new(Mail::new(
            required("RESEND_API_KEY")?,
            required("CLUMSIES_EMAIL_FROM")?,
            required("CLUMSIES_EMAIL_CODE_SECRET")?,
        )?));
    }
    let callback = format!("{origin}/api/auth/github/callback");
    if let Some(port) = local_port("CLUMSIES_DEV_GITHUB_PORT", local)? {
        if setting("CLUMSIES_GITHUB_CLIENT_ID").is_some()
            || setting("CLUMSIES_GITHUB_CLIENT_SECRET").is_some()
        {
            return Err("remove GitHub credentials for local tests".into());
        }
        methods.github = Some(Arc::new(GitHub::local(port, callback)?));
    } else if setting("CLUMSIES_GITHUB_CLIENT_ID").is_some()
        || setting("CLUMSIES_GITHUB_CLIENT_SECRET").is_some()
    {
        methods.github = Some(Arc::new(GitHub::new(
            required("CLUMSIES_GITHUB_CLIENT_ID")?,
            required("CLUMSIES_GITHUB_CLIENT_SECRET")?,
            callback,
        )?));
    }
    let mock = local_port("CLUMSIES_DEV_GOOGLE_PORT", local)?;
    let google = setting("CLUMSIES_GOOGLE_CLIENT_ID").is_some()
        || setting("CLUMSIES_GOOGLE_CLIENT_SECRET").is_some();
    if google || mock.is_some() {
        let (issuer, id, secret) = if let Some(port) = mock {
            if google {
                return Err("remove Google credentials for local tests".into());
            }
            (
                format!("http://127.0.0.1:{port}/clumsies"),
                "clumsies".into(),
                "local".into(),
            )
        } else {
            (
                "https://accounts.google.com".into(),
                required("CLUMSIES_GOOGLE_CLIENT_ID")?,
                required("CLUMSIES_GOOGLE_CLIENT_SECRET")?,
            )
        };
        methods.google = Some(Arc::new(
            DiscoveredOidcProvider::discover(
                &issuer,
                id,
                secret,
                format!("{origin}/api/auth/google/callback"),
            )
            .await?,
        ));
    }
    Ok(methods)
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
    let methods = sign_in(address).await?;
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
