//! Personal CLI, lifecycle hooks and stdio MCP share a scoped local client.
mod account;
mod args;
mod hook;
mod input;
mod mcp;

use args::{Action, Cli, Revision};
use clap::Parser;
use clumsies_bridge::{
    api::{Command, Envelope, HostCommand, Problem},
    hosts,
    ipc::Client,
    library::Query,
    session,
    settings::{Status, owner_status},
};
use clumsies_memory::{Id, experience::Actor, knowledge::Change};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    process::ExitCode,
};

type Result<T> = std::result::Result<T, Problem>;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let output = match cli.command {
        Action::Hook { host, managed } => {
            hook::run(host.into(), managed).await;
            return ExitCode::SUCCESS;
        }
        Action::Mcp { host } => mcp::serve(host).await.map(|_| Value::Null),
        command => run(command).await,
    };
    match output {
        Ok(value) => {
            if !value.is_null()
                && let Err(error) = emit(&value, cli.json)
                && error.kind() != io::ErrorKind::BrokenPipe
            {
                eprintln!("无法写入标准输出。");
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            if cli.json {
                eprintln!("{}", json!({"error":error}));
            } else {
                eprintln!("{} ({})", error.message, error.code);
            }
            ExitCode::FAILURE
        }
    }
}

fn emit(value: &Value, compact: bool) -> io::Result<()> {
    let mut out = io::stdout().lock();
    if compact {
        writeln!(out, "{value}")
    } else {
        writeln!(out, "{value:#}")
    }
}

fn invalid() -> Problem {
    Problem::new("invalid", "请检查命令参数和输入格式。")
}
fn typed<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|_| invalid())
}
fn encoded(value: impl Serialize) -> Result<Value> {
    serde_json::to_value(value).map_err(|_| invalid())
}
async fn call(client: &Client, library: Option<Id>, command: Command) -> Result<Value> {
    client.call(Envelope { library, command }).await
}
async fn status(client: &Client) -> Result<Status> {
    typed(call(client, None, Command::Status).await?)
}
fn change(r: Revision, change: Change) -> Command {
    Command::Change {
        id: r.id,
        version: r.version,
        change: Box::new(change),
    }
}
fn agent(command: HostCommand) -> Command {
    Command::Host(Box::new(command))
}

async fn run(command: Action) -> Result<Value> {
    let client = Client::local()?;
    if matches!(command, Action::Stop) {
        return call(&client, None, Command::Shutdown).await;
    }
    if matches!(command, Action::Status) {
        // Deserializing an older daemon's reply into Status would invent
        // model: null and installed_hosts: [] for fields it never provided.
        return Ok(owner_status(
            call(&client, None, Command::Status).await?,
            env!("CARGO_PKG_VERSION"),
        ));
    }
    let current = status(&client).await?;
    let command = match command {
        Action::Login { options } => return account::login(&client, options).await,
        Action::Logout => {
            let account = current.library.map(|l| l.account.library);
            let revoked = call(&client, account, Command::Logout).await?;
            return Ok(json!({"signed_out":true,"remote_revoked":revoked}));
        }
        command => command,
    };
    let open = current
        .library
        .ok_or_else(|| Problem::new("signed_out", "请先登录个人账号。"))?;
    let library = open.account.library;
    let mut settings = open.settings;
    let connect = matches!(command, Action::Connect { .. });
    let request = match command {
        Action::Connect { host } | Action::Disconnect { host } => {
            return encoded(
                hosts::connect(&client, library, settings, host.into(), connect).await?,
            );
        }
        Action::Import { file } => {
            return encoded(session::import_file(&client, library, &file).await?);
        }
        Action::Configure => {
            let mut values = encoded(settings.values)?;
            let patch: serde_json::Map<String, Value> = input::json()?;
            values.as_object_mut().ok_or_else(invalid)?.extend(patch);
            settings.values = typed(values)?;
            Command::Configure(settings)
        }
        Action::Sync => Command::Sync,
        Action::Rebuild => Command::Rebuild,
        Action::List {
            collection,
            search,
            offset,
            limit,
        } => Command::Query(Query {
            collection: input::category(&collection)?,
            text: search,
            offset,
            limit,
        }),
        Action::Nodes { text, offset } => Command::Entities { text, offset },
        Action::Node { id, offset } => Command::EntityMemories { id, offset },
        Action::Identity => Command::ResolveIdentity(input::json()?),
        Action::Detail { id, offset } => Command::Detail { id, offset },
        Action::Source {
            event,
            version,
            offset,
        } => Command::Source(clumsies_bridge::api::SourceRequest {
            event,
            version,
            offset,
        }),
        Action::Correct(r) => change(
            r,
            Change::Correct {
                meaning: input::json()?,
            },
        ),
        Action::Revoke(r) => change(r, Change::Revoke),
        Action::Resume(r) => change(r, Change::Resume),
        Action::Protect { record: r, off } => Command::Protect {
            id: r.id,
            version: r.version,
            enabled: !off,
        },
        Action::Release(r) => Command::ReleaseOriginals {
            id: r.id,
            version: r.version,
        },
        Action::Delete(r) => Command::Delete {
            id: r.id,
            version: r.version,
        },
        Action::Assess { record: r, cue } => Command::Capacity {
            id: r.id,
            version: r.version,
            cue,
        },
        Action::Prompt(e) => agent(HostCommand::Prompt(e.observation(Actor::User)?)),
        Action::Observe { event, actor } => agent(HostCommand::Observe(
            event.observation(input::category(&actor)?)?,
        )),
        Action::Adopt {
            host,
            session,
            recall,
        } => agent(HostCommand::Adopt {
            host,
            session,
            recall,
            used: input::json()?,
        }),
        Action::Learn { host } => agent(HostCommand::Learn {
            host,
            proposal: input::json()?,
        }),
        Action::Recall {
            event,
            historical,
            as_of,
            known_at,
            quote,
            target,
        } => {
            let mut request = event.query()?;
            request.historical = historical;
            request.as_of = as_of;
            request.known_at = known_at;
            request.quote = quote;
            request.target = target;
            agent(HostCommand::Recall(request))
        }
        _ => return Err(invalid()),
    };
    let result = call(&client, Some(library), request).await?;
    Ok(if result.is_null() {
        json!({"ok":true})
    } else {
        result
    })
}
