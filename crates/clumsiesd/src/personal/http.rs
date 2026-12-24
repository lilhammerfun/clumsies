//! Shared policy for the authenticated cloud endpoint and opt-in models.
//! HTTP is restricted to a loopback development service. Cross-origin
//! redirection, credentials in a URL and implicit replay are prohibited.
use super::{Error, Result};
use clumsies_memory::RuleError;
use reqwest::{Client, Response};
use serde::de::DeserializeOwned;
use std::time::Duration;
use url::{Host, Url};

pub(super) fn endpoint(raw: &str) -> Result<Url> {
    let url = Url::parse(raw.trim()).map_err(|_| RuleError::Invalid("service URL"))?;
    let local = match url.host() {
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        Some(Host::Domain("localhost")) => true,
        _ => false,
    };
    if !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !(url.scheme() == "https" || (url.scheme() == "http" && local))
    {
        return Err(RuleError::Invalid("HTTPS service URL").into());
    }
    Ok(url)
}
pub(super) fn client(timeout: Duration) -> Result<Client> {
    with_connect_timeout(timeout, Duration::from_secs(4))
}

pub(super) fn with_connect_timeout(timeout: Duration, connect: Duration) -> Result<Client> {
    Client::builder()
        .timeout(timeout)
        .connect_timeout(timeout.min(connect))
        .retry(reqwest::retry::never())
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| Error::Offline)
}

pub(super) async fn bounded<T: DeserializeOwned>(
    mut response: Response,
    limit: usize,
) -> Result<T> {
    if response.content_length().is_some_and(|n| n > limit as u64) {
        return Err(Error::Integrity);
    }
    let mut buffer = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| Error::Offline)? {
        if chunk.len() > limit - buffer.len() {
            return Err(Error::Integrity);
        }
        buffer.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&buffer).map_err(|_| Error::Integrity)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credentials_cannot_be_redirected_or_embedded() {
        for invalid in [
            "http://example.org",
            "https://ab:pass@example.org",
            "https://example.org/?token=z",
            "file:///tmp",
        ] {
            assert!(endpoint(invalid).is_err(), "{invalid}");
        }
        for valid in [
            "http://127.0.0.1:9201",
            "http://[::1]/api",
            "https://memory.example.org/api",
        ] {
            assert!(endpoint(valid).is_ok(), "{valid}");
        }
    }
}
