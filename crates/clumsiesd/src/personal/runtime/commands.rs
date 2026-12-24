//! Typed owner commands and the smaller, consent-checked host interface.
use super::{Command, Error, Profile, Result, Services, Value, json};
use crate::personal::{
    observation::SourceAccess,
    store::{Fields, Statements},
};
use clumsies_bridge::{
    api::{HostCommand, PromptResult},
    settings::{LibraryStatus, Settings},
};
use clumsies_memory::{
    RuleError,
    experience::{Actor, ObservationInput},
    knowledge::Change,
    recall::Request,
    text,
};
use std::time::{Duration, Instant};

impl Profile {
    pub(super) async fn status(&self) -> Result<LibraryStatus> {
        let settings = self.db.settings().await?;
        let (generation, memories, experiences) = self
            .db
            .read(|tx| {
                let generation = tx
                    .one("SELECT generation FROM library WHERE singleton=1", &[])?
                    .ok_or(Error::Integrity)?
                    .int("generation")?;
                let memories = tx.count(
                    "SELECT count(*) AS n FROM records
                 WHERE kind='knowledge' AND deleted=false AND status<>'revoked'",
                    &[],
                )?;
                let experiences = tx.count(
                    "SELECT count(*) AS n FROM records WHERE kind='experience' AND deleted=false",
                    &[],
                )?;
                Ok((generation, memories, experiences))
            })
            .await?;
        let sync = self
            .db
            .sync_status(
                settings.values.sync_originals,
                self.synchronize.try_lock().is_err(),
            )
            .await?;
        let index = self.index.status().await?;
        let hosts = settings.values.hosts.clone();
        let library = self.account.library;
        let installed_hosts =
            tokio::task::spawn_blocking(move || clumsies_bridge::hosts::installed(library, hosts))
                .await
                .unwrap_or_default();
        Ok(LibraryStatus {
            account: self.account.clone(),
            settings,
            installed_hosts,
            generation,
            memories,
            experiences,
            sync,
            index,
        })
    }

    pub(super) async fn execute(&self, services: &Services, command: Command) -> Result<Value> {
        let db = &self.db;
        let response = match command {
            Command::GraphOverview => return json(db.graph_overview().await?),
            Command::GraphSearch(q) => return json(db.graph_search(q).await?),
            Command::GraphNeighbors { focus, offset } => {
                return json(db.graph_neighbors(focus, offset).await?);
            }
            Command::Query(q) => return json(db.query(q).await?),
            Command::Entities { text, offset } => return json(db.entities(text, offset).await?),
            Command::EntityMemories { id, offset } => {
                return json(db.entity_memories(id, offset).await?);
            }
            Command::ResolveIdentity(edit) => json(db.resolve_identity(edit).await?)?,
            Command::Detail { id, offset } => return json(db.detail(id, offset).await?),
            Command::Source(source) => return json(db.source(source).await?),
            Command::Provided { recall } => return json(db.provided(recall).await?),
            Command::Sync => {
                if !self.sync().await? {
                    self.changed.notify_one();
                }
                return json(
                    db.sync_status(db.settings().await?.values.sync_originals, false)
                        .await?,
                );
            }
            Command::Rebuild => {
                self.index.request_rebuild();
                self.index_pending.notify_one();
                return json(self.index.status().await?);
            }
            Command::Configure(settings) => {
                if settings.values.external_analysis && services.feedback_scope().is_none() {
                    return Err(RuleError::Invalid("external analysis service").into());
                }
                let prior = db.settings().await?;
                let saved = db.configure(settings.version, settings.values).await?;
                if prior.values.local_models != saved.values.local_models {
                    self.index.request_rebuild();
                }
                json(saved)?
            }
            Command::RetryExtraction { version } => {
                db.retry_extraction(version).await?;
                Value::Null
            }
            Command::PreviewHistory => return json(db.preview_history().await?),
            Command::ProcessHistory { snapshot } => {
                db.process_history(snapshot).await?;
                Value::Null
            }
            Command::Change {
                id,
                version,
                change,
            } => json(db.change(id, version, *change).await?)?,
            Command::Protect {
                id,
                version,
                enabled,
            } => json(db.change(id, version, Change::Protect { enabled }).await?)?,
            Command::Delete { id, version } => {
                db.delete(id, version).await?;
                Value::Null
            }
            Command::ReleaseOriginals { id, version } => {
                json(db.release_originals(id, version).await?)?
            }
            Command::Capacity { id, version, cue } => {
                json(db.assess(&self.index, id, version, cue).await?)?
            }
            Command::Import(page) => json(services.import(db, page).await?)?,
            Command::Host(command) => return self.host(services, *command).await,
            _ => return Err(Error::Denied),
        };
        self.wake();
        Ok(response)
    }

    async fn host(&self, services: &Services, command: HostCommand) -> Result<Value> {
        let settings = self.db.settings().await?;
        if !settings.values.allows(command.host()) {
            return Err(Error::Denied);
        }
        let timeout =
            Duration::from_millis(u64::from((settings.values.budget_ms.max_ms() / 4).min(100)));
        let result = match command {
            HostCommand::Observe(input) => json(
                services
                    .observe(&self.db, input, SourceAccess::Host, timeout)
                    .await?,
            )?,
            HostCommand::HookFollowUp { input, prompt } => {
                if self.db.hook_follow_up(input, prompt).await? {
                    self.wake();
                }
                return Ok(Value::Null);
            }
            HostCommand::Prompt(input) => {
                return json(self.prompt(services, input, settings, timeout).await?);
            }
            HostCommand::HookPrompt(input) => {
                let version = settings.version;
                let observe = settings.values.observe;
                let mut result = self.prompt(services, input, settings, timeout).await?;
                if observe && let Some(outcome) = &result.recall {
                    result.reuse = self.hook_context.lock().await.update(version, outcome);
                }
                return json(result);
            }
            HostCommand::ResetContext { host, session } => {
                let key = clumsies_memory::stable_id("session", &[&host, &session]);
                self.hook_context.lock().await.reset(key);
                return Ok(Value::Null);
            }
            HostCommand::ContextWritten {
                host,
                session,
                recall,
            } => {
                let key = clumsies_memory::stable_id("session", &[&host, &session]);
                self.hook_context.lock().await.written(key, recall);
                return Ok(Value::Null);
            }
            HostCommand::Recall(req) => {
                return json(
                    self.db
                        .recall(&self.index, req, settings, Instant::now())
                        .await?,
                );
            }
            HostCommand::Adopt {
                host,
                session,
                recall,
                used,
            } => return json(self.db.adopt(host, session, recall, used).await?),
            HostCommand::Learn { host, proposal } => json(self.db.learn(&host, *proposal).await?)?,
        };
        self.wake();
        Ok(result)
    }

    async fn prompt(
        &self,
        services: &Services,
        input: ObservationInput,
        settings: Settings,
        timeout: Duration,
    ) -> Result<PromptResult> {
        input.validate(super::now())?;
        if input.actor != Actor::User {
            return Err(RuleError::Invalid("expected a user prompt").into());
        }
        if !settings.values.observe && !settings.values.recall {
            return Err(Error::Denied);
        }
        let request = Request {
            host: input.source.host.clone(),
            session: input.source.session.clone(),
            request_id: input.source.event.clone(),
            query: text::short(&input.text, 16000),
            project: input.project.clone(),
            as_of: None,
            known_at: None,
            response_to: input.response_to,
            goal: input.experience,
            historical: false,
            quote: false,
            target: None,
            exclude: Vec::new(),
        };
        let observation = if settings.values.observe {
            Some(
                services
                    .observe(&self.db, input, SourceAccess::Host, timeout)
                    .await?,
            )
        } else {
            None
        };
        // Commit the event and its attribution first. The retrieval clock is
        // shared by every subsequent subquery, including graph and source reads.
        let result = if settings.values.recall {
            self.db
                .prompt_recall(&self.index, request, settings)
                .await
                .map(Some)
        } else {
            Ok(None)
        };
        if observation.is_some() {
            self.wake();
        }
        Ok(PromptResult {
            observation,
            recall: result?,
            reuse: Vec::new(),
        })
    }
}
