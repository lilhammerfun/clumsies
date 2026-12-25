//! A successful test is a short-lived offer, never permission to process
//! a conversation. Switching libraries invalidates all outstanding offers.
use super::{Active, Arc, Daemon, Error, Id, Problem, Result, Services, Store, Value, json};
use crate::{
    credentials,
    personal::{
        analysis::{Endpoint, ModelConfig},
        store::History,
    },
};
use clumsies_bridge::{
    api::ModelSource,
    settings::{ExtractionGrant, ModelCheck, ModelStatus, Settings},
};
use clumsies_memory::RuleError;
use std::time::{Duration, Instant};

const VALIDITY: Duration = Duration::from_secs(300);

#[derive(Default)]
pub(super) struct Verification {
    pending: Option<Id>,
    offer: Option<Verified>,
}

struct Verified {
    ticket: Id,
    issued: Instant,
    version: Id,
    endpoint: Endpoint,
    credential: Option<Id>,
    config: Option<ModelConfig>,
    history: History,
}

fn expired() -> Error {
    Error::Service(Problem::new(
        "model_expired",
        "验证已失效，请重新测试连接。",
    ))
}

pub(super) fn owner(active: Option<&Active>, library: Option<Id>) -> Result<&Active> {
    let active = active.ok_or(Error::SignedOut)?;
    if library != Some(active.profile.account.library) {
        return Err(Error::Switched);
    }
    Ok(active)
}

impl Active {
    pub(super) async fn model_status(&self, settings: &Settings) -> Result<Option<ModelStatus>> {
        let Some(endpoint) = &self.services.extractor else {
            return Ok(None);
        };
        let connected = settings
            .extraction
            .is_some_and(|g| g.enabled && g.scope == endpoint.extraction_scope());
        let (pending, failed) = if connected {
            self.profile.db.extraction_counts().await?
        } else {
            (0, 0)
        };
        Ok(Some(ModelStatus {
            origin: endpoint.origin(),
            model: endpoint.model_name().into(),
            environment: settings.extraction.and_then(|g| g.credential).is_none(),
            connected,
            pending,
            failed,
        }))
    }

    async fn replace(&mut self, endpoint: Option<Endpoint>) {
        self.extraction.shutdown().await;
        self.services.extractor = endpoint;
        self.start_extraction();
        self.profile.wake();
    }
}

impl Daemon {
    pub(super) async fn restore_model(&self, library: Id, store: &Store) -> Result<Services> {
        let mut services = self.services.clone();
        let prefs = store.settings().await?;
        let Some(grant) = prefs.extraction else {
            return Ok(services);
        };
        if let Some(item) = grant.credential {
            let vault = credentials::for_model::<ModelConfig>(&self.root, library, item);
            let Ok(Ok(saved)) = tokio::task::spawn_blocking(move || vault.load()).await else {
                // A locked vault is not a revoked grant. Keep the queue intact
                // and never forward it to an environment preset instead.
                services.extractor = None;
                tracing::warn!("Model credentials unavailable. Extraction paused.");
                return Ok(services);
            };
            services.extractor = saved
                .and_then(|v| v.endpoint().ok())
                .filter(|e| e.extraction_scope() == grant.scope);
        }
        if grant.enabled
            && !services
                .extractor
                .as_ref()
                .is_some_and(|e| e.extraction_scope() == grant.scope)
        {
            store
                .set_extraction(
                    prefs.version,
                    Some(ExtractionGrant {
                        enabled: false,
                        ..grant
                    }),
                    History::default(),
                )
                .await?;
        }
        Ok(services)
    }

    pub(super) async fn check_model(
        &self,
        library: Option<Id>,
        source: ModelSource,
    ) -> Result<Value> {
        // Never hold a profile, account lock or database handle over model I/O.
        let ticket = Id::new_v4();
        let (session, version, endpoint, credential, config) = {
            let active = self.active.read().await;
            let open = owner(active.as_ref(), library)?;
            let prefs = open.profile.db.settings().await?;
            if !prefs.values.observe || !prefs.values.keep_originals {
                return Err(Error::Denied);
            }
            let (endpoint, item, config) = match source {
                ModelSource::Manual {
                    url,
                    model,
                    api_key,
                    private_http_origin,
                } => {
                    let (value, endpoint) = ModelConfig {
                        url,
                        model,
                        api_key,
                        private_http_origin,
                    }
                    .prepare_manual()?;
                    (endpoint, Some(Id::new_v4()), Some(value))
                }
                ModelSource::Environment => (
                    self.services.extractor.clone().ok_or_else(expired)?,
                    None,
                    None,
                ),
                ModelSource::Saved => (
                    open.services.extractor.clone().ok_or_else(expired)?,
                    prefs.extraction.ok_or_else(expired)?.credential,
                    None,
                ),
                ModelSource::SavedModel { credential, model } => {
                    let current = open.services.extractor.as_ref().ok_or_else(expired)?;
                    if !prefs.extraction.is_some_and(|g| {
                        g.credential == Some(credential) && g.scope == current.extraction_scope()
                    }) {
                        return Err(expired());
                    }
                    let value = current.with_model_name(model);
                    (value.endpoint()?, Some(Id::new_v4()), Some(value))
                }
            };
            // An earlier slow test must never replace a later provider's result.
            *open.verified.lock().await = Verification {
                pending: Some(ticket),
                offer: None,
            };
            (
                Arc::downgrade(&open.profile),
                prefs.version,
                endpoint,
                item,
                config,
            )
        };
        endpoint.check_model().await?;
        let active = self.active.read().await;
        let open = owner(active.as_ref(), library)?;
        if !session.ptr_eq(&Arc::downgrade(&open.profile)) || open.profile.expired() {
            return Err(Error::Switched);
        }
        if open.profile.db.settings().await?.version != version {
            return Err(expired());
        }
        let history = open.profile.db.history().await?;
        let result = ModelCheck {
            ticket,
            origin: endpoint.origin(),
            model: endpoint.model_name().into(),
            conversations: history.conversations,
            messages: history.len(),
        };
        let mut verification = open.verified.lock().await;
        if verification.pending != Some(ticket) {
            return Err(expired());
        }
        verification.pending = None;
        verification.offer = Some(Verified {
            ticket,
            issued: Instant::now(),
            version,
            endpoint,
            credential,
            config,
            history,
        });
        let pending = Arc::downgrade(&open.verified);
        tokio::spawn(async move {
            tokio::time::sleep(VALIDITY).await;
            if let Some(value) = pending.upgrade() {
                value.lock().await.offer.take_if(|p| p.ticket == ticket);
            }
        });
        json(result)
    }

    async fn forget_key(&self, library: Id, item: Id) -> Result<()> {
        let vault = credentials::for_model::<ModelConfig>(&self.root, library, item);
        tokio::task::spawn_blocking(move || vault.clear())
            .await
            .map_err(|_| Error::Credentials)?
            .map_err(|_| Error::Credentials)
    }

    pub(super) async fn connect_model(
        &self,
        library: Option<Id>,
        ticket: Id,
        include_history: bool,
    ) -> Result<Value> {
        let mut active = self.active.write().await;
        let open = active.as_mut().ok_or(Error::SignedOut)?;
        owner(Some(open), library)?;
        let library = open.profile.account.library;
        let checked = open
            .verified
            .lock()
            .await
            .offer
            .take_if(|p| p.ticket == ticket)
            .filter(|p| p.issued.elapsed() < VALIDITY)
            .ok_or_else(expired)?;
        let prefs = open.profile.db.settings().await?;
        if prefs.version != checked.version {
            return Err(expired());
        }
        let grant = ExtractionGrant {
            scope: checked.endpoint.extraction_scope(),
            credential: checked.credential,
            enabled: true,
        };
        let new_item = checked.credential.zip(checked.config);
        let added = new_item.as_ref().map(|v| v.0);
        if let Some((item, config)) = new_item {
            let vault = credentials::for_model(&self.root, library, item);
            tokio::task::spawn_blocking(move || vault.replace(&config))
                .await
                .map_err(|_| Error::Credentials)?
                .map_err(|_| Error::Credentials)?;
        }
        let history = if include_history {
            checked.history
        } else {
            History::default()
        };
        if let Err(e) = open
            .profile
            .db
            .set_extraction(checked.version, Some(grant), history)
            .await
        {
            if let Some(item) = added {
                self.forget_key(library, item).await?;
            }
            return Err(e);
        }
        open.replace(Some(checked.endpoint)).await;
        if let Some(old) = prefs.extraction.and_then(|g| g.credential)
            && Some(old) != grant.credential
        {
            self.forget_key(library, old).await?;
        }
        Ok(Value::Null)
    }

    pub(super) async fn disconnect_model(&self, library: Option<Id>, version: Id) -> Result<Value> {
        let mut active = self.active.write().await;
        let open = active.as_mut().ok_or(Error::SignedOut)?;
        owner(Some(open), library)?;
        let prefs = open.profile.db.settings().await?;
        if prefs.version != version {
            return Err(RuleError::StaleRevision.into());
        }
        *open.verified.lock().await = Verification::default();
        open.profile
            .db
            .set_extraction(version, None, History::default())
            .await?;
        open.replace(self.services.extractor.clone()).await;
        if let Some(old) = prefs.extraction.and_then(|g| g.credential) {
            self.forget_key(open.profile.account.library, old).await?;
        }
        Ok(Value::Null)
    }
}
