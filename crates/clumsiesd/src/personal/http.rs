//! Shared policy for the authenticated cloud endpoint and opt-in models.
//! Only explicitly approved model endpoints may use HTTP beyond loopback.
//! Credentials in URLs, redirects and implicit replay are prohibited.
use super::{Error, Result};
use clumsies_memory::RuleError;
use reqwest::{Client, ClientBuilder, Response};
use serde::de::DeserializeOwned;
use std::time::Duration;
use url::{Host, Url};

fn parse(raw: &str) -> Result<Url> {
    let url = Url::parse(raw.trim()).map_err(|_| RuleError::Invalid("service URL"))?;
    if !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(RuleError::Invalid("service URL").into());
    }
    Ok(url)
}

pub(super) fn endpoint(raw: &str) -> Result<Url> {
    let url = parse(raw)?;
    let local = match url.host() {
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        Some(Host::Domain("localhost")) => true,
        _ => false,
    };
    if !(url.scheme() == "https" || (url.scheme() == "http" && local)) {
        return Err(RuleError::Invalid("HTTPS service URL").into());
    }
    Ok(url)
}

/// Never infer permission for cleartext from a DNS result.
pub(super) fn private_http(url: &Url) -> bool {
    url.scheme() == "http"
        && match url.host() {
            Some(Host::Ipv4(address)) => address.is_private(),
            Some(Host::Ipv6(address)) => address.is_unique_local(),
            _ => false,
        }
}

pub(super) fn private_model_endpoint(raw: &str, approved: &str) -> Result<Url> {
    let url = parse(raw)?;
    if !private_http(&url) || url.origin().ascii_serialization() != approved {
        return Err(RuleError::Invalid("HTTPS service URL").into());
    }
    Ok(url)
}

pub(super) fn client(timeout: Duration) -> Result<Client> {
    with_connect_timeout(timeout, Duration::from_secs(4))
}

fn builder(timeout: Duration, connect: Duration) -> ClientBuilder {
    Client::builder()
        .timeout(timeout)
        .connect_timeout(timeout.min(connect))
        .retry(reqwest::retry::never())
        .redirect(reqwest::redirect::Policy::none())
}

pub(super) fn with_connect_timeout(timeout: Duration, connect: Duration) -> Result<Client> {
    builder(timeout, connect)
        .build()
        .map_err(|_| Error::Offline)
}

pub(super) fn model_client(url: &Url, timeout: Duration) -> Result<Client> {
    let client = builder(timeout, Duration::from_secs(4));
    // A system proxy must not receive a local HTTP endpoint's bearer token.
    let client = if url.scheme() == "http" {
        client.no_proxy()
    } else {
        client
    };
    client.build().map_err(|_| Error::Offline)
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
