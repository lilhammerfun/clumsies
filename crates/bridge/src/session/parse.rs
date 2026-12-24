//! Parse visible conversation events. A Codex response_item may duplicate
//! its event_msg and contain developer messages. Use only the visible event
//! for conversation text and only named tool items from the response stream.
use crate::hosts::events::{observed, tool_status};
use clumsies_memory::{
    experience::{Actor, ObservationInput, Source},
    stable_id, text,
};
use serde_json::Value;

#[derive(Default)]
pub(super) struct Transcript {
    claude: super::claude::Claude,
    session: Option<String>,
    project: Option<clumsies_memory::world::Entity>,
    repository: bool,
    last_message: Option<(clumsies_memory::Id, bool)>,
    turn: Option<String>,
    prompts: u32,
    replies: u32,
    pending: std::collections::HashMap<clumsies_memory::Id, clumsies_memory::Id>,
}

impl Transcript {
    pub fn parse(&mut self, line: &[u8]) -> Result<Vec<ObservationInput>, ()> {
        let row: Value = serde_json::from_slice(line).map_err(|_| ())?;
        if row.get("source").is_some() && row.get("actor").is_some() {
            return serde_json::from_value(row).map(|v| vec![v]).map_err(|_| ());
        }
        let mut events = self.visible(&row)?;
        events.retain_mut(|input| {
            let source = &input.source;
            if input.actor == Actor::Tool {
                if input.text.starts_with("mcp__clumsies__") {
                    return false;
                }
                // Correlate parallel tool calls by their host ID, never by
                // the order of replies. Bound memory even for malformed files.
                if let Some(id) = source.event.strip_prefix("tool:") {
                    let mut result = source.clone();
                    result.event = format!("result:{id}");
                    if self.pending.len() >= 2048 {
                        self.pending.clear();
                    }
                    self.pending.insert(result.id(), source.id());
                }
            } else if input.actor == Actor::Result && source.event.starts_with("result:") {
                let Some(tool) = self.pending.remove(&source.id()) else {
                    return false;
                };
                input.response_to = Some(tool);
            }
            true
        });
        Ok(events)
    }

    fn visible(&mut self, row: &Value) -> Result<Vec<ObservationInput>, ()> {
        let at = row["timestamp"]
            .as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|v| v.timestamp_millis());
        let kind = row["type"].as_str().ok_or(())?;
        if let Some(session) = row["sessionId"].as_str() {
            let mut events = self.claude.events(row, session, at)?;
            let project = crate::hosts::project::imported(row);
            for event in &mut events {
                event.project.clone_from(&project);
            }
            return Ok(events);
        }
        let data = &row["payload"];
        let event = data["type"].as_str().unwrap_or_default();
        if kind == "session_meta" {
            *self = Self {
                session: Some(data["id"].as_str().ok_or(())?.into()),
                project: crate::hosts::project::imported(data),
                repository: crate::hosts::project::declared(data).is_some(),
                ..Default::default()
            };
            return Ok(vec![]);
        }
        if kind == "turn_context" {
            if let Some(project) = crate::hosts::project::declared(data) {
                self.project = Some(project);
                self.repository = true;
            } else if !self.repository && data.get("cwd").is_some() {
                self.project = crate::hosts::project::imported(data);
            }
        }
        if let Some(turn) = data["turn_id"].as_str()
            && (kind == "turn_context" || kind == "event_msg")
            && self.turn.as_deref() != Some(turn)
        {
            self.turn = Some(turn.into());
            self.last_message = None;
            self.prompts = 0;
            self.replies = 0;
        }
        let status;
        let completed;
        let (actor, role, value) = match (kind, event) {
            ("event_msg", "item_completed") => {
                let item = &data["item"];
                let (actor, role, block_kind) = match item["type"].as_str() {
                    Some("UserMessage") => (Actor::User, "prompt", "text"),
                    Some("AgentMessage") if item["phase"] == "commentary" => {
                        (Actor::Assistant, "progress", "Text")
                    }
                    Some("AgentMessage") => (Actor::Assistant, "reply", "Text"),
                    _ => return Ok(vec![]),
                };
                completed = item["content"]
                    .as_array()
                    .ok_or(())?
                    .iter()
                    .filter(|b| b["type"] == block_kind)
                    .filter_map(|b| b["text"].as_str())
                    .collect::<Vec<_>>()
                    .join(
                        "
",
                    );
                (actor, role, Some(completed.as_str()))
            }
            ("event_msg", "user_message") => (Actor::User, "prompt", data["message"].as_str()),
            ("event_msg", "agent_message") if data["phase"] == "commentary" => {
                (Actor::Assistant, "progress", data["message"].as_str())
            }
            ("event_msg", "agent_message") => (Actor::Assistant, "reply", data["message"].as_str()),
            ("event_msg", "turn_aborted") => {
                (Actor::Result, "interrupt", Some("用户中断了这次行动"))
            }
            ("response_item", "function_call" | "custom_tool_call") => {
                (Actor::Tool, "tool", data["name"].as_str())
            }
            ("response_item", "function_call_output" | "custom_tool_call_output") => {
                status = tool_status(data).unwrap_or_else(|| "工具已返回，执行状态未知".into());
                (Actor::Result, "result", Some(status.as_str()))
            }
            _ => return Ok(vec![]),
        };
        let Some(body) = value.filter(|s| !s.trim().is_empty()) else {
            return Ok(vec![]);
        };
        let session = self.session.as_deref().ok_or(())?;
        // Some Codex versions emit both the old visible event and the
        // completed item. Keep distinct utterances, including literal repeats.
        if matches!(role, "prompt" | "reply" | "progress") {
            let message = stable_id("visible-message", &[session, role, body]);
            let item = event == "item_completed";
            if self.last_message == Some((message, !item)) {
                self.last_message = None;
                return Ok(vec![]);
            }
            self.last_message = Some((message, item));
        }
        let fallback = || {
            stable_id(
                "event-fallback",
                &[session, role, &at.unwrap_or_default().to_string(), body],
            )
            .to_string()
        };
        let id = match role {
            "tool" | "result" => data["call_id"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(fallback),
            "progress" => fallback(),
            "prompt" | "reply" => {
                let sequence = if role == "prompt" {
                    &mut self.prompts
                } else {
                    &mut self.replies
                };
                *sequence += 1;
                if *sequence == 1 {
                    self.turn.clone().unwrap_or_else(fallback)
                } else {
                    fallback()
                }
            }
            _ => self.turn.clone().unwrap_or_else(fallback),
        };
        let source = Source {
            host: "codex".into(),
            session: session.into(),
            event: format!("{role}:{id}"),
        };
        let mut event = if actor == Actor::Tool {
            observed(source, actor, &text::short(body, 120), at)
        } else {
            observed(source, actor, body, at)
        };
        event.project.clone_from(&self.project);
        Ok(vec![event])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn canonical_turn_keys_skip_hidden_content_and_duplicates() {
        let mut p = Transcript::default();
        for row in [
            json!({"type":"session_meta","payload":{"id":"s"}}),
            json!({"type":"turn_context","payload":{"turn_id":"t"}}),
            json!({"type":"response_item","payload":{"type":"message","role":"developer","content":"private"}}),
        ] {
            assert!(p.parse(row.to_string().as_bytes()).unwrap().is_empty());
        }
        let event =
            json!({"type":"event_msg","payload":{"type":"user_message","message":"比较方案"}});
        let v = p.parse(event.to_string().as_bytes()).unwrap();
        assert_eq!(v[0].source.event, "prompt:t");
        let event = json!({"type":"assistant","sessionId":"s","uuid":"id","message":{"content":[
            {"type":"thinking","thinking":"private"},{"type":"text","text":"done"},{"type":"tool_use","id":"t","name":"run","input":{"secret":1}}]}});
        let v = p.parse(event.to_string().as_bytes()).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].text, "done");
        assert_eq!(v[1].text, "run");
    }

    #[test]
    fn imports_pair_tool_results_without_copying_their_payloads() {
        let mut p = Transcript::default();
        let mut parse = |v: Value| p.parse(v.to_string().as_bytes()).unwrap();
        parse(json!({"type":"session_meta","payload":{"id":"long"}}));
        let action = parse(
            json!({"type":"response_item","payload":{"type":"function_call","call_id":"a","name":"run","arguments":"private"}}),
        );
        parse(
            json!({"type":"response_item","payload":{"type":"function_call","call_id":"b","name":"read"}}),
        );
        let answer = parse(
            json!({"type":"response_item","payload":{"type":"function_call_output","call_id":"a","output":"secret", "exit_code":4}}),
        );
        assert_eq!(answer[0].response_to, Some(action[0].source.id()));
        assert_eq!(answer[0].text, "进程退出码 4");
        let other = parse(
            json!({"type":"response_item","payload":{"type":"function_call_output","call_id":"b","output":"secret"}}),
        );
        assert_eq!(other[0].text, "工具已返回，执行状态未知");
        let result = parse(
            json!({"type":"assistant","sessionId":"s","uuid":"i","message":{"content":[
            {"type":"tool_use","id":"a","name":"run","input":{"secret":1}}]}}),
        );
        let reply = parse(
            json!({"type":"user","sessionId":"s","uuid":"r","message":{"content":[
            {"type":"tool_result","tool_use_id":"a","content":[{"type":"text","text":"secret"}],"is_error":true}]}}),
        );
        assert_eq!(reply[0].response_to, Some(result[0].source.id()));
        assert_eq!(reply[0].text, "工具报告错误");
    }

    #[test]
    fn completed_codex_items_replay_hook_ids_without_injected_messages() {
        let mut parser = Transcript::default();
        let mut parse = |row: Value| parser.parse(row.to_string().as_bytes()).unwrap();
        parse(json!({"type":"session_meta","payload":{"id":"s"}}));
        parse(json!({"type":"event_msg","payload":{"type":"task_started","turn_id":"turn"}}));
        assert!(
            parse(json!({"type":"response_item","payload":{"type":"message",
            "role":"user","content":[{"type":"input_text","text":"<environment_context>"}]}}))
            .is_empty()
        );
        let user = parse(
            json!({"type":"event_msg","payload":{"type":"item_completed","turn_id":"turn",
            "item":{"type":"UserMessage","content":[{"type":"text","text":"比较方案"},{"type":"image","text":"private"}]}}}),
        );
        assert_eq!(user[0].source.event, "prompt:turn");
        assert_eq!(user[0].text, "比较方案");
        assert!(
            parse(
                json!({"type":"event_msg","payload":{"type":"user_message","message":"比较方案"}})
            )
            .is_empty()
        );
        let answer = parse(
            json!({"type":"event_msg","payload":{"type":"item_completed","turn_id":"turn",
            "item":{"type":"AgentMessage","phase":"final_answer","content":[{"type":"Text","text":"完成"}]}}}),
        );
        assert_eq!(answer[0].source.event, "reply:turn");
        assert_eq!(answer[0].text, "完成");
    }

    #[test]
    fn claude_prompt_and_final_reply_share_ids_with_live_hooks() {
        use crate::hosts::{Host, events::from_hook};
        let mut parser = Transcript::default();
        let mut parse = |row: Value| parser.parse(row.to_string().as_bytes()).unwrap();
        let prompt = parse(
            json!({"type":"user","sessionId":"s","promptId":"turn","uuid":"user-1","message":{"content":"比较方案"}}),
        );
        let action = parse(
            json!({"type":"assistant","sessionId":"s","uuid":"agent-1","message":{
            "stop_reason":"tool_use","content":[{"type":"text","text":"正在处理"},{"type":"tool_use","name":"read","id":"tool"}]}}),
        );
        assert_eq!(action[0].source.event, "reply:agent-1");
        parse(
            json!({"type":"user","sessionId":"s","uuid":"user-2","message":{"content":[{"type":"tool_result","tool_use_id":"tool"}]}}),
        );
        let answer = parse(json!({"type":"assistant","sessionId":"s","uuid":"agent-2",
            "message":{"stop_reason":"end_turn","content":[{"type":"text","text":"完成"}]}}));
        for (event, imported) in [("UserPromptSubmit", prompt), ("Stop", answer)] {
            let live = from_hook(
                Host::Claude,
                &json!({"session_id":"s","hook_event_name":event,"prompt_id":"turn",
                "prompt":"比较方案","last_assistant_message":"完成"}),
            );
            assert_eq!(live[0].source.id(), imported[0].source.id());
        }
    }
}
