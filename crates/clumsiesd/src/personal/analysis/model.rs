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
}

pub(super) fn problem(code: &str, message: &str) -> Error {
    Error::Service(Problem::new(code, message))
}

impl ModelConfig {
    pub(super) fn preset(read: impl Fn(&str) -> Option<String>) -> Option<Endpoint> {
        let url = read("URL").filter(|url| !url.trim().is_empty())?;
        let value = Self {
            url,
            model: read("MODEL").unwrap_or_default(),
            api_key: read("API_KEY").unwrap_or_default(),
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
        let url = http::endpoint(&self.url).map_err(|_| {
            problem(
                "model_url",
                "请填写完整的 HTTPS 接口地址，不要包含凭据、查询参数或片段。本机服务可用 HTTP。",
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
            client: http::client(Duration::from_secs(60))?,
            url,
            model: Some(model.to_owned()),
            api_key: (!key.is_empty()).then(|| key.to_owned()),
        })
    }
}

impl Endpoint {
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
    }
}
