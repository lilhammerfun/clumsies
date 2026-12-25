//! Model connectivity is verified with the production extraction pipeline,
//! without creating observations, claims, graph nodes or search history.
use super::{Endpoint, Error, Material, Result, http};
use clumsies_bridge::api::Problem;
use clumsies_memory::{Id, stable_id};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Serialize, Deserialize)]
pub(in crate::personal) struct ModelConfig {
    pub url: String,
    pub model: String,
    pub api_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_http_origin: Option<String>,
}

pub(super) fn problem(code: &str, message: &str) -> Error {
    Error::Service(Problem::new(code, message))
}

impl ModelConfig {
    /// Resolve only new manual connections. The tested route is also the one
    /// saved in the vault. Existing grants remain bound to their exact URL.
    pub fn prepare_manual(mut self) -> Result<(Self, Endpoint)> {
        let mut endpoint = self.endpoint()?;
        let path = endpoint.url.path().trim_end_matches('/');
        if path.is_empty() || path.ends_with("/v1") {
            let base = if path.is_empty() { "/v1" } else { path };
            let route = format!("{base}/chat/completions");
            endpoint.url.set_path(&route);
            self.url = endpoint.url.to_string();
            if self.url.len() > 1024 {
                return Err(problem("model_url", "接口地址过长，请检查后重试。"));
            }
        }
        Ok((self, endpoint))
    }

    pub(super) fn preset(read: impl Fn(&str) -> Option<String>) -> Option<Endpoint> {
        let url = read("URL").filter(|url| !url.trim().is_empty())?;
        let value = Self {
            url,
            model: read("MODEL").unwrap_or_default(),
            api_key: read("API_KEY").unwrap_or_default(),
            private_http_origin: None,
        };
        // A broken preset must not prevent sign-in, local recall or a manual connection.
        value
            .endpoint()
            .inspect_err(|_| {
                tracing::warn!(
                    "Invalid extraction preset. Use desktop settings to connect a model."
                );
            })
            .ok()
    }

    pub fn endpoint(&self) -> Result<Endpoint> {
        let url = match &self.private_http_origin {
            Some(origin) => http::private_model_endpoint(&self.url, origin),
            None => http::endpoint(&self.url),
        }
        .map_err(|_| {
            problem(
                "model_url",
                "请使用完整的 HTTPS 地址。HTTP 仅限本机或经确认的内网 IP。",
            )
        })?;
        let model = self.model.trim();
        let key = self.api_key.trim();
        if self.url.len() > 1024
            || model.is_empty()
            || model.len() > 192
            || model.chars().any(char::is_control)
            || key.len() > 1024
            || !key.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(problem(
                "model_input",
                "请检查接口地址、模型名称和 API 密钥。",
            ));
        }
        if matches!(url.host_str(), Some("api.deepseek.com" | "api.openai.com")) && key.is_empty() {
            return Err(problem("model_auth", "请填写 API 密钥。"));
        }
        Ok(Endpoint {
            client: http::model_client(&url, Duration::from_secs(60))?,
            url,
            model: Some(model.to_owned()),
            api_key: (!key.is_empty()).then(|| key.to_owned()),
        })
    }
}

impl Endpoint {
    pub fn with_model_name(&self, model: String) -> ModelConfig {
        ModelConfig {
            url: self.url.to_string(),
            model,
            api_key: self.api_key.clone().unwrap_or_default(),
            private_http_origin: http::private_http(&self.url).then(|| self.origin()),
        }
    }

    pub fn model_name(&self) -> &str {
        self.model.as_deref().unwrap_or_default()
    }

    pub fn extraction_scope(&self) -> Id {
        stable_id(
            "knowledge_extraction",
            &[self.url.as_str(), self.model_name()],
        )
    }

    pub async fn check_model(&self) -> Result<()> {
        match tokio::time::timeout(Duration::from_secs(121), self.sample_relation()).await {
            Ok(Ok(true)) => Ok(()),
            Err(_) => Err(problem(
                "model_timeout",
                "提取测试超时，请稍后重试或更换模型。",
            )),
            Ok(Err(Error::Offline)) => Err(problem(
                "model_offline",
                "无法连接模型服务。请检查接口地址和网络后重试。",
            )),
            Ok(Err(e @ Error::Service(_))) => Err(e),
            _ => Err(problem(
                "model_output",
                "模型未能从示例中识别人物与项目的关系。请换用支持 JSON 输出的模型重试。",
            )),
        }
    }

    async fn sample_relation(&self) -> Result<bool> {
        // Use an empty local catalog, just like the first observation in a new library.
        let text = "王蕾是星河项目的创始人。";
        let sample = [Material {
            id: stable_id("model_check", &["sample"]),
            experience: Id::new_v4(),
            mentions: crate::personal::world::Catalog::default().mentions(text),
            occurred_at: 1_735_689_600_000,
            user: text.into(),
        }];
        let entities = self.extract(&sample).await?.entities;
        if entities.len() < 2 {
            return Ok(false);
        }
        let facts = self.relations(&sample, &entities).await?;
        Ok(facts.iter().any(|p| {
            p.meaning.claim.as_ref().is_some_and(|claim| {
                let [who, project] = claim.participants.as_slice() else {
                    return false;
                };
                claim.predicate == "founded"
                    && who.entity.kind == "person"
                    && who.entity.name == "王蕾"
                    && project.entity.kind == "project"
                    && project.entity.name == "星河"
            })
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_base_addresses_resolve_once_and_restore_the_verified_route() {
        let origin = "http://10.1.2.3:8100";
        for (input, route) in [
            ("", "/v1/chat/completions"),
            ("/", "/v1/chat/completions"),
            ("/v1", "/v1/chat/completions"),
            ("/v1/", "/v1/chat/completions"),
            ("/api/v1/", "/api/v1/chat/completions"),
            ("/v1/chat/completions", "/v1/chat/completions"),
            ("/chat/completions", "/chat/completions"),
            ("/custom", "/custom"),
        ] {
            let config = ModelConfig {
                url: format!("{origin}{input}"),
                model: "example".into(),
                api_key: "mock".into(),
                private_http_origin: Some(origin.into()),
            };
            let (saved, tested) = config.prepare_manual().unwrap();
            assert_eq!(tested.url.as_str(), format!("{origin}{route}"));
            assert_eq!(saved.url, tested.url.as_str());
            let restored = saved.endpoint().unwrap();
            assert_eq!(restored.extraction_scope(), tested.extraction_scope());
            assert_eq!(restored.url, tested.url);
        }
    }

    #[test]
    fn manual_settings_and_presets_share_the_same_validation() {
        let from = |url: &str, model: &str| {
            ModelConfig::preset(|key| match key {
                "URL" => Some(url.to_owned()),
                "MODEL" => Some(model.to_owned()),
                _ => None,
            })
        };
        let local = "http://127.0.0.1:8081/v1/chat/completions";
        assert_eq!(from(local, " local ").unwrap().model_name(), "local");
        assert!(from(local, " ").is_none());
        assert!(from("https://api.deepseek.com/chat/completions", "test").is_none());
        assert!(from("http://example.org/llm", "local").is_none());
        assert!(from("https://example.org/model?secret=example", "local").is_none());
        assert!(from("https://me:pw@example.org", "local").is_none());
        assert!(from("https://example.org/llm", "a\nb").is_none());
        assert!(from("http://10.1.2.3:8100/v1/chat/completions", "local").is_none());
    }

    #[test]
    fn private_http_requires_matching_consent_on_test_and_restore() {
        for origin in [
            "http://10.1.2.3:8100",
            "http://172.31.0.1",
            "http://192.168.1.5",
            "http://[fd12::1]:9090",
        ] {
            let mut config: ModelConfig = serde_json::from_value(serde_json::json!({
                "url":format!("{origin}/v1/chat/completions"),"model":"example","api_key":"mock",
            }))
            .unwrap();
            assert!(config.endpoint().is_err());
            assert!(http::endpoint(&config.url).is_err());
            config.private_http_origin = Some(origin.into());
            assert_eq!(config.endpoint().unwrap().origin(), origin);
            let changed = config
                .endpoint()
                .unwrap()
                .with_model_name("replacement".into());
            assert_eq!(changed.url, config.url);
            assert_eq!(changed.api_key, config.api_key);
            assert_eq!(changed.endpoint().unwrap().model_name(), "replacement");
            let mut restored: ModelConfig =
                serde_json::from_slice(&serde_json::to_vec(&config).unwrap()).unwrap();
            assert_eq!(restored.endpoint().unwrap().origin(), origin);
            for other in [
                "http://10.1.2.3:8101",
                "http://10.1.2.4:8100",
                "https://10.1.2.3:8100",
            ] {
                restored.url = other.into();
                assert!(restored.endpoint().is_err());
            }
        }
    }

    #[test]
    fn confirmation_does_not_allow_public_or_ambiguous_http_targets() {
        for raw in [
            "http://example.org",
            "http://server.local",
            "http://192.169.0.1",
            "http://172.15.0.1",
            "http://172.32.0.1",
            "http://0.0.0.0",
            "http://169.254.169.254",
            "http://[fe80::1]",
            "http://[::ffff:8.8.8.8]",
            "http://user:pass@10.1.2.3/v1",
            "http://10.1.2.3/v1?token=x",
            "http://10.1.2.3/v1#secret",
            "ftp://10.1.2.3/file",
        ] {
            let approved = url::Url::parse(raw).unwrap().origin().ascii_serialization();
            assert!(
                http::private_model_endpoint(raw, &approved).is_err(),
                "{raw}"
            );
        }
    }
}
