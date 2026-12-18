//! Read secrets and conversation text from stdin, never process arguments.
use super::{Problem, Result, args::Event};
use clumsies_memory::{
    experience::{Actor, ObservationInput, Source},
    recall::Request,
};
use serde::de::DeserializeOwned;
use std::io::{self, Read};

fn invalid() -> Problem {
    Problem::new("input", "请检查标准输入的编码、长度或 JSON 格式。")
}

pub fn stdin(limit: usize) -> Result<String> {
    let mut value = String::new();
    io::stdin()
        .take(limit as u64 + 1)
        .read_to_string(&mut value)
        .map_err(|_| invalid())?;
    if value.len() > limit || value.trim().is_empty() {
        return Err(invalid());
    }
    if value.ends_with('\n') {
        value.pop();
        if value.ends_with('\r') {
            value.pop();
        }
    }
    Ok(value)
}

pub fn code(piped: bool) -> Result<String> {
    if piped {
        stdin(16)
    } else {
        rpassword::prompt_password("邮箱验证码: ").map_err(|_| invalid())
    }
}

pub fn json<T: DeserializeOwned>() -> Result<T> {
    serde_json::from_str(&stdin(4 * 1024 * 1024)?).map_err(|_| invalid())
}

pub fn category<T: DeserializeOwned>(value: &str) -> Result<T> {
    serde_json::from_value(serde_json::Value::String(value.to_owned()))
        .map_err(|_| Problem::new("category", "未知的类型。"))
}

impl Event {
    pub fn observation(self, actor: Actor) -> Result<ObservationInput> {
        Ok(ObservationInput {
            source: Source {
                host: self.host,
                session: self.session,
                event: self.event,
            },
            project: self
                .project
                .as_deref()
                .map(clumsies_memory::world::Entity::project),
            actor,
            text: stdin(clumsies_memory::experience::MAX_SOURCE_BYTES)?,
            occurred_at: None,
            response_to: self.response_to,
            experience: self.goal,
            recall_id: None,
            partial: false,
        })
    }
    pub fn query(self) -> Result<Request> {
        Ok(Request {
            host: self.host,
            session: self.session,
            request_id: self.event,
            query: stdin(65536)?,
            project: self
                .project
                .as_deref()
                .map(clumsies_memory::world::Entity::project),
            as_of: None,
            known_at: None,
            response_to: self.response_to,
            goal: self.goal,
            historical: false,
            quote: false,
            target: None,
            exclude: vec![],
        })
    }
}
