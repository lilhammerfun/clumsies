//! Transport for optional model decisions. Only the application can select
//! input records and grant these services access. Models receive no credentials
//! except their own API key, and cannot call local application commands.
mod deferred;
mod extractor;
mod feedback;
mod system_one;
mod worker;

use super::{Error, Result, http};
use clumsies_bridge::settings::SystemOneMode;
use clumsies_memory::{Id, RuleError, stable_id};
use reqwest::Client;
use serde::{Serialize, de::DeserializeOwned};
use std::{env, time::Duration};
use url::Url;

pub(super) use deferred::{Pending, Reviews};
pub(super) use extractor::Material;
pub(super) use system_one::Exchange;

#[derive(Clone, Default)]
pub(super) struct Services {
    pub judge: Option<Endpoint>,
    pub extractor: Option<Endpoint>,
    mode: SystemOneMode,
}

#[derive(Clone)]
pub(super) struct Endpoint {
    client: Client,
    url: Url,
    api_key: Option<String>,
    model: Option<String>,
}
impl Services {
    pub fn judge_mode(&self) -> Option<SystemOneMode> {
        self.judge.as_ref().map(|_| self.mode)
    }

    pub fn background_judge(&self) -> bool {
        self.judge_mode() == Some(SystemOneMode::Background)
    }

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
        let selected = self
            .judge
            .as_ref()
            .and_then(|endpoint| endpoint.model.as_deref());
        // Preserve the existing consent key for endpoints without a selector.
        Some(match selected {
            Some(name) => stable_id("analysis_services", &[judge, extractor, model, name]),
            None => stable_id("analysis_services", &[judge, extractor, model]),
        })
    }

    #[cfg(test)]
    pub fn with_background_judge(mut self) -> Self {
        self.mode = SystemOneMode::Background;
        self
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
            mode: SystemOneMode::Inline,
        }
    }
    pub fn configured() -> Result<Self> {
        let mode = match env::var("CLUMSIES_SYSTEMONE_MODE").as_deref() {
            Ok("background") => SystemOneMode::Background,
            Err(env::VarError::NotPresent) | Ok("inline" | "") => SystemOneMode::Inline,
            _ => return Err(RuleError::Invalid("CLUMSIES_SYSTEMONE_MODE").into()),
        };
        let judge = match mode {
            SystemOneMode::Inline => {
                Endpoint::configured("SYSTEMONE", Duration::from_millis(120), None)?
            }
            // Allow the initial TLS handshake through a desktop proxy.
            // A failed request must never resend a conversation fragment.
            SystemOneMode::Background => Endpoint::configured(
                "SYSTEMONE",
                Duration::from_secs(45),
                Some(Duration::from_secs(12)),
            )?,
        };
        // Extraction never runs in the hook.
        let extractor = Endpoint::configured("EXTRACTOR", Duration::from_secs(60), None)?;
        if extractor.as_ref().is_some_and(|s| s.model.is_none()) {
            return Err(RuleError::Invalid("CLUMSIES_EXTRACTOR_MODEL").into());
        }
        Ok(Self {
            judge,
            extractor,
            mode,
        })
    }
}
impl Endpoint {
    pub fn origin(&self) -> String {
        self.url.origin().ascii_serialization()
    }

    fn configured(
        prefix: &str,
        timeout: Duration,
        connect: Option<Duration>,
    ) -> Result<Option<Self>> {
        let get = |key: &str| {
            env::var(format!("CLUMSIES_{prefix}_{key}"))
                .ok()
                .filter(|s| !s.trim().is_empty())
        };
        let Some(url) = get("URL") else {
            return Ok(None);
        };
        Ok(Some(Self {
            client: match connect {
                Some(limit) => http::with_connect_timeout(timeout, limit)?,
                None => http::client(timeout)?,
            },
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
    fn mode_is_visible_only_when_a_judge_is_configured() {
        assert_eq!(Services::default().judge_mode(), None);
        let services = Services::testing("https://example.org/decisions".parse().unwrap());
        assert_eq!(services.judge_mode(), Some(SystemOneMode::Inline));
        let scope = services.scope();
        let services = services.with_background_judge();
        assert_eq!(services.judge_mode(), Some(SystemOneMode::Background));
        assert_eq!(scope, services.scope());
    }

    #[test]
    fn scope_distinguishes_paths_roles_and_models_but_not_keys() {
        let mut services = Services::testing("https://example.org/api/one".parse().unwrap());
        let original = services.scope();
        let judge = services.judge.as_mut().unwrap();
        judge.api_key = Some("rotated".into());
        assert_eq!(judge.origin(), "https://example.org");
        assert_eq!(services.scope(), original);
        services.judge.as_mut().unwrap().model = Some("other".into());
        assert_ne!(services.scope(), original);
        services.judge.as_mut().unwrap().model = Some("tests".into());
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
