//! Transport for optional model decisions. Only the application can select
//! input records and grant these services access. Models receive no credentials
//! except their own API key, and cannot call local application commands.
mod decision_config;
mod deferred;
mod extractor;
mod feedback;
mod model;
mod system_one;
mod worker;

use super::{Error, Result, http};
use clumsies_bridge::settings::SystemOneMode;
use clumsies_memory::{Id, stable_id};
use reqwest::Client;
use serde::{Serialize, de::DeserializeOwned};
use std::{env, time::Duration};
use url::Url;

pub(super) use deferred::{Pending, Reviews};
pub(super) use extractor::Material;
pub(super) use model::ModelConfig;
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

    /// Retain existing feedback-only grants, including the optional model
    /// selector. An LLM has a separate recipient, scope and queue.
    pub fn feedback_scope(&self) -> Option<Id> {
        let judge = self.judge.as_ref()?;
        let url = judge.url.as_str();
        Some(match judge.model.as_deref() {
            Some(name) => stable_id("analysis_services", &[url, "", "", name]),
            None => stable_id("analysis_services", &[url, "", ""]),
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
    pub fn configured() -> Self {
        let (judge, mode) = decision_config::configured(|key| env::var_os(key));
        // Extraction never runs in the hook.
        let extractor =
            ModelConfig::preset(|key| env::var(format!("CLUMSIES_EXTRACTOR_{key}")).ok());
        Self {
            judge,
            extractor,
            mode,
        }
    }
}
impl Endpoint {
    pub fn origin(&self) -> String {
        self.url.origin().ascii_serialization()
    }

    fn configured(
        read: impl Fn(&str) -> Option<String>,
        timeout: Duration,
        connect: Option<Duration>,
    ) -> Result<Option<Self>> {
        let get = |key: &str| read(key).filter(|s| !s.trim().is_empty());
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
        let result = req.send().await.map_err(|error| {
            if error.is_timeout() {
                model::problem("model_timeout", "模型响应超时，请稍后重试或更换模型。")
            } else {
                Error::Offline
            }
        })?;
        if !result.status().is_success() {
            return Err(match result.status().as_u16() {
                401 | 403 => model::problem(
                    "model_auth",
                    "服务拒绝了请求。请检查 API 密钥和模型访问权限。",
                ),
                402 | 429 => {
                    model::problem("model_limit", "模型服务暂时不可用。请检查额度或稍后再试。")
                }
                400 | 404 | 422 => model::problem(
                    "model_request",
                    "请检查接口地址和模型名称，确认模型支持 JSON 输出。",
                ),
                _ => Error::Offline,
            });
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
        let scope = services.feedback_scope();
        let services = services.with_background_judge();
        assert_eq!(services.judge_mode(), Some(SystemOneMode::Background));
        assert_eq!(scope, services.feedback_scope());
    }

    #[test]
    fn scope_distinguishes_paths_roles_and_models_but_not_keys() {
        let mut services = Services::testing("https://example.org/api/one".parse().unwrap());
        let original = services.feedback_scope();
        let judge = services.judge.as_mut().unwrap();
        judge.api_key = Some("rotated".into());
        assert_eq!(judge.origin(), "https://example.org");
        assert_eq!(services.feedback_scope(), original);
        services.judge.as_mut().unwrap().model = Some("other".into());
        assert_ne!(services.feedback_scope(), original);
        services.judge.as_mut().unwrap().model = Some("tests".into());
        let endpoint = services.extractor.as_mut().unwrap();
        let extraction = endpoint.extraction_scope();
        endpoint.api_key = Some("rotated".into());
        assert_eq!(endpoint.extraction_scope(), extraction);
        endpoint.model = Some("changed".into());
        assert_ne!(endpoint.extraction_scope(), extraction);
        endpoint.model = Some("tests".into());
        endpoint.url.set_path("/api/two");
        assert_ne!(endpoint.extraction_scope(), extraction);
        assert_eq!(services.feedback_scope(), original);
        services.judge = None;
        assert_eq!(services.feedback_scope(), None);
    }
}
