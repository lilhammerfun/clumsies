//! Transport for optional model decisions. Only the application can select
//! input records and grant these services access. Models receive no credentials
//! except their own API key, and cannot call local application commands.
mod extractor;
mod feedback;
mod system_one;
mod worker;

use super::{Error, Result, http};
use clumsies_memory::{Id, RuleError, stable_id};
use reqwest::Client;
use serde::{Serialize, de::DeserializeOwned};
use std::{env, time::Duration};
use url::Url;

pub(super) use extractor::Material;
pub(super) use system_one::Exchange;

#[derive(Clone)]
pub(super) struct Services {
    pub judge: Option<Endpoint>,
    pub extractor: Option<Endpoint>,
}

#[derive(Clone)]
pub(super) struct Endpoint {
    client: Client,
    url: Url,
    api_key: Option<String>,
    model: Option<String>,
}
impl Services {
    /// Bind both recipients of one grant, excluding bearer credentials.
    /// Rotate an API key without changing the recipient.
    pub fn scope(&self) -> Option<Id> {
        if self.judge.is_none() && self.extractor.is_none() {
            return None;
        }
        let judge = self.judge.as_ref().map_or("", |e| e.url.as_str());
        let extractor = self.extractor.as_ref().map_or("", |e| e.url.as_str());
        let model = self
            .extractor
            .as_ref()
            .and_then(|e| e.model.as_deref())
            .unwrap_or_default();
        Some(stable_id("analysis_services", &[judge, extractor, model]))
    }

    #[cfg(test)]
    pub fn testing(url: Url) -> Self {
        let endpoint = Endpoint {
            client: http::client(Duration::from_secs(3)).unwrap(),
            url,
            api_key: None,
            model: Some("tests".into()),
        };
        Self {
            judge: Some(endpoint.clone()),
            extractor: Some(endpoint),
        }
    }
    pub fn configured() -> Result<Self> {
        let judge = Endpoint::configured("SYSTEMONE", Duration::from_millis(120))?;
        let extractor = Endpoint::configured("EXTRACTOR", Duration::from_secs(18))?;
        if extractor.as_ref().is_some_and(|s| s.model.is_none()) {
            return Err(RuleError::Invalid("CLUMSIES_EXTRACTOR_MODEL").into());
        }
        Ok(Self { judge, extractor })
    }
}
impl Endpoint {
    pub fn origin(&self) -> String {
        self.url.origin().ascii_serialization()
    }

    fn configured(prefix: &str, timeout: Duration) -> Result<Option<Self>> {
        let get = |key: &str| {
            env::var(format!("CLUMSIES_{prefix}_{key}"))
                .ok()
                .filter(|s| !s.trim().is_empty())
        };
        let Some(url) = get("URL") else {
            return Ok(None);
        };
        Ok(Some(Self {
            client: http::client(timeout)?,
            url: http::endpoint(&url)?,
            api_key: get("API_KEY"),
            model: get("MODEL"),
        }))
    }
    async fn ask<T: DeserializeOwned>(&self, input: &impl Serialize) -> Result<T> {
        let mut req = self.client.post(self.url.clone()).json(input);
        if let Some(key) = &self.api_key {
            req = req.bearer_auth(key);
        }
        let result = req.send().await.map_err(|_| Error::Offline)?;
        if !result.status().is_success() {
            return Err(Error::Offline);
        }
        http::bounded(result, 128 * 1024).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_distinguishes_paths_roles_and_models_but_not_keys() {
        let mut services = Services::testing("https://example.org/api/one".parse().unwrap());
        let original = services.scope();
        let judge = services.judge.as_mut().unwrap();
        judge.api_key = Some("rotated".into());
        assert_eq!(judge.origin(), "https://example.org");
        assert_eq!(services.scope(), original);
        services.extractor.as_mut().unwrap().model = Some("changed".into());
        assert_ne!(services.scope(), original);
        services.extractor.as_mut().unwrap().model = Some("tests".into());
        let extractor = services.extractor.take();
        let only_judge = services.scope();
        assert_ne!(only_judge, original);
        services.judge = None;
        assert_eq!(services.scope(), None);
        services.extractor = extractor;
        assert_ne!(services.scope(), only_judge);
        services.judge = services.extractor.clone();
        assert_eq!(services.scope(), original);
        services.judge.as_mut().unwrap().url.set_path("/api/two");
        assert_ne!(services.scope(), original);
    }
}
