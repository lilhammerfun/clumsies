//! Normalize only the public fields of host events. Filesystem paths,
//! environment, hidden reasoning and arbitrary tool arguments stay out.
use super::Host;
use clumsies_memory::{
    Id,
    experience::{Actor, MAX_SOURCE_BYTES, ObservationInput, Source},
    text,
};
use serde_json::Value;

pub(crate) fn observed(
    source: Source,
    actor: Actor,
    body: &str,
    at: Option<i64>,
) -> ObservationInput {
    let mut end = body.len().min(MAX_SOURCE_BYTES);
    while !body.is_char_boundary(end) {
        end -= 1;
    }
    ObservationInput {
        project: None,
        source,
        actor,
        text: body[..end].to_owned(),
        occurred_at: at,
        response_to: None,
        experience: None,
        recall_id: None,
        partial: end < body.len(),
    }
}

/// Persist status metadata only. Command arguments and output can contain
/// arbitrary files, access tokens and tool-injected instructions.
pub(crate) fn tool_status(data: &Value) -> Option<String> {
    if let Some(code) = data["exit_code"].as_i64() {
        Some(format!("进程退出码 {code}"))
    } else if let Some(success) = data["success"].as_bool() {
        Some(
            if success {
                "工具报告成功"
            } else {
                "工具报告失败"
            }
            .to_owned(),
        )
    } else if data["is_error"] == true {
        Some("工具报告错误".into())
    } else {
        None
    }
}

// A message or tool ID identifies an individual event, not the user's turn.
pub fn hook_prompt_id(source: &Source, body: &Value) -> Option<Id> {
    let turn = body["turn_id"]
        .as_str()
        .or_else(|| body["prompt_id"].as_str())?;
    Some(
        Source {
            event: format!("prompt:{turn}"),
            ..source.clone()
        }
        .id(),
    )
}

pub fn from_hook(host: Host, body: &Value) -> Vec<ObservationInput> {
    let Some(session) = body["session_id"].as_str().filter(|s| !s.is_empty()) else {
        return vec![];
    };
    let event = body["hook_event_name"].as_str().unwrap_or_default();
    let key = body["turn_id"]
        .as_str()
        .or_else(|| body["prompt_id"].as_str())
        .or_else(|| body["message_id"].as_str())
        .or_else(|| body["uuid"].as_str());
    let key = key
        .map(str::to_owned)
        .unwrap_or_else(|| Id::new_v4().to_string());
    let source = |role: &str, id: &str| Source {
        host: host.name().into(),
        session: session.into(),
        event: format!("{role}:{id}"),
    };
    let message = |role, actor, value: Option<&str>| {
        value
            .filter(|s| !s.trim().is_empty())
            .map(|s| observed(source(role, &key), actor, s, None))
            .into_iter()
            .collect::<Vec<_>>()
    };
    let mut events = match event {
        "UserPromptSubmit" => message("prompt", Actor::User, body["prompt"].as_str()),
        "Stop" => message(
            "reply",
            Actor::Assistant,
            body["last_assistant_message"].as_str(),
        ),
        "Interrupt" => message("interrupt", Actor::Result, Some("用户中断了这次行动")),
        "PostToolUse" => {
            let Some(name) = body["tool_name"].as_str().filter(|s| !s.is_empty()) else {
                return vec![];
            };
            if name.starts_with("mcp__clumsies__") {
                return vec![];
            }
            let id = body["tool_use_id"].as_str().unwrap_or(&key);
            let action = observed(
                source("tool", id),
                Actor::Tool,
                &text::short(name, 120),
                None,
            );
            let outcome = tool_status(&body["tool_response"]);
            let mut events = vec![action];
            if let Some(value) = outcome {
                let mut result = observed(source("result", id), Actor::Result, &value, None);
                result.response_to = Some(events[0].source.id());
                events.push(result);
            }
            events
        }
        _ => vec![],
    };
    if !events.is_empty() {
        let project = super::project::live(body);
        for event in &mut events {
            event.project.clone_from(&project);
        }
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn permission_and_tool_payloads_are_not_user_feedback() {
        let data = json!({"hook_event_name":"PostToolUse","session_id":"a","turn_id":"b","tool_use_id":"c",
            "tool_name":"Bash","tool_input":{"command":"secret"},"tool_response":{"stdout":"secret","exit_code":0}});
        let events = from_hook(Host::Codex, &data);
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].response_to, Some(events[0].source.id()));
        assert!(
            events
                .iter()
                .all(|v| !v.text.contains("secret") && v.actor != Actor::User)
        );
        let replay = from_hook(Host::Codex, &data);
        for (original, repeated) in events.iter().zip(replay) {
            assert_eq!(original.source.id(), repeated.source.id());
        }
    }
}
