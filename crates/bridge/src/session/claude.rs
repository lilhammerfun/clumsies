use crate::hosts::events::{observed, tool_status};
use clumsies_memory::{
    experience::{Actor, ObservationInput, Source},
    text,
};
use serde_json::Value;

/// Claude identifies a prompt and its Stop hook by prompt_id. The transcript
/// puts promptId only on the user message; tool results can sit in between.
#[derive(Default)]
pub(super) struct Claude {
    prompt: Option<(String, String)>,
}
impl Claude {
    pub(super) fn events(
        &mut self,
        row: &Value,
        session: &str,
        at: Option<i64>,
    ) -> Result<Vec<ObservationInput>, ()> {
        if row["isMeta"] == true || row["isSidechain"] == true {
            return Ok(vec![]);
        }
        let (role, actor) = match row["type"].as_str() {
            Some("user") => ("prompt", Actor::User),
            Some("assistant") => ("reply", Actor::Assistant),
            _ => return Ok(vec![]),
        };
        let id = row["uuid"]
            .as_str()
            .or_else(|| row["message"]["id"].as_str())
            .ok_or(())?;
        let source = |role: &str, id: &str| Source {
            host: "claude".into(),
            session: session.into(),
            event: format!("{role}:{id}"),
        };
        let mut out = Vec::new();
        let mut messages = vec![];
        let content = &row["message"]["content"];
        if let Some(body) = content.as_str() {
            messages.push(body);
        }
        if let Some(items) = content.as_array() {
            for block in items {
                match block["type"].as_str() {
                    Some("text") => {
                        if let Some(body) = block["text"].as_str() {
                            messages.push(body);
                        }
                    }
                    Some("tool_use") => {
                        let key = block["id"].as_str().ok_or(())?;
                        let name = block["name"].as_str().ok_or(())?;
                        out.push(observed(
                            source("tool", key),
                            Actor::Tool,
                            &text::short(name, 120),
                            at,
                        ));
                    }
                    Some("tool_result") => {
                        let key = block["tool_use_id"].as_str().ok_or(())?;
                        let status =
                            tool_status(block).unwrap_or_else(|| "工具已返回，执行状态未知".into());
                        out.push(observed(source("result", key), Actor::Result, &status, at));
                    }
                    _ => {}
                }
            }
        }
        if !messages.is_empty() {
            let body = messages.join("\n");
            if !body.trim().is_empty() {
                let key = if actor == Actor::User {
                    let prompt = row["promptId"].as_str().filter(|v| !v.is_empty());
                    self.prompt = prompt.map(|key| (session.to_owned(), key.to_owned()));
                    prompt.unwrap_or(id)
                } else if matches!(
                    row["message"]["stop_reason"].as_str(),
                    Some("end_turn" | "stop_sequence")
                ) {
                    self.prompt
                        .as_ref()
                        .filter(|(user_session, _)| user_session == session)
                        .map_or(id, |(_, key)| key.as_str())
                } else {
                    id
                };
                out.insert(0, observed(source(role, key), actor, &body, at));
            }
        }
        Ok(out)
    }
}
