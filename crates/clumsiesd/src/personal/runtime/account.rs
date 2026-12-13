//! Sign-in, token persistence and profile lifetime. Login proof and session
//! secrets remain private to the daemon, including across browser redirects.

use super::{
    Account, Active, Arc, AtomicBool, CredentialStore, Daemon, Error, Id, Index, Mutex, Notify,
    Pending, Profile, Redemption, Result, ServerCredentials, Service, Store,
};
use crate::credentials::CredentialStoreError;
use clumsies_bridge::api::BrowserChallenge;
use clumsies_memory::{
    RuleError,
    sync::{Credentials, Session},
};
use url::Url;

impl Daemon {
    pub(super) async fn vault<T: Send + 'static>(
        &self,
        operation: impl FnOnce(&dyn CredentialStore) -> std::result::Result<T, CredentialStoreError>
        + Send
        + 'static,
    ) -> Result<T> {
        let vault = self.credentials.clone();
        tokio::task::spawn_blocking(move || operation(vault.as_ref()))
            .await
            .map_err(|_| Error::Credentials)?
            .map_err(|_| Error::Credentials)
    }

    async fn require_signed_out(&self) -> Result<()> {
        if self.active.read().await.is_some() {
            return Err(RuleError::InvalidTransition.into());
        }
        Ok(())
    }

    pub(super) async fn password(
        &self,
        server: &str,
        register: bool,
        input: Credentials,
    ) -> Result<Account> {
        let mut pending = self.login.lock().await;
        self.require_signed_out().await?;
        *pending = None;
        let service = Service::new(server)?;
        let session = service.authenticate(register, input).await?;
        self.signed_in(service, session).await
    }

    pub(super) async fn browser(&self, server: &str) -> Result<BrowserChallenge> {
        let mut pending = self.login.lock().await;
        self.require_signed_out().await?;
        let service = Service::new(server)?;
        let challenge = service.browser().await?;
        let mut url = Url::parse(&challenge.url).map_err(|_| Error::Integrity)?;
        url.set_query(None);
        super::super::http::endpoint(url.as_str())?;
        *pending = Some(Pending {
            service,
            redemption: Redemption {
                id: challenge.id,
                proof: challenge.proof,
            },
        });
        Ok(BrowserChallenge {
            id: challenge.id,
            url: challenge.url,
        })
    }

    pub(super) async fn complete(&self, id: Id) -> Result<Option<Account>> {
        let mut pending = self.login.lock().await;
        self.require_signed_out().await?;
        let flow = pending
            .as_ref()
            .filter(|p| p.redemption.id == id)
            .ok_or(Error::Switched)?;
        let Some(session) = flow.service.redeem(&flow.redemption).await? else {
            return Ok(None);
        };
        let authenticated = pending.take().ok_or(Error::Switched)?;
        self.signed_in(authenticated.service, session)
            .await
            .map(Some)
    }

    async fn signed_in(&self, service: Service, session: Session) -> Result<Account> {
        let stored = ServerCredentials {
            server_url: service.address().to_owned(),
            account: session.account,
            username: session.username,
            access_token: session.token.clone(),
            expires_at: session.expires_at,
        };
        let result = self.activate(stored, true).await;
        if result.is_err() {
            let _ = service.logout(&session.token).await;
        }
        result
    }

    pub(super) async fn activate(&self, stored: ServerCredentials, save: bool) -> Result<Account> {
        let service = Service::new(&stored.server_url)?;
        let library = service.library(stored.account);
        let root = self.root.join("libraries").join(library.to_string());
        std::fs::create_dir_all(&root)?;
        let db = Store::open(&root, library).await?;
        db.bind_analysis(self.services.scope()).await?;
        let index = Index::new(db.clone(), self.root.join("models"));
        let account = Account {
            id: stored.account,
            device: db.device,
            library,
            username: stored.username.clone(),
            server: stored.server_url.clone(),
            expires_at: stored.expires_at,
        };
        let profile = Arc::new(Profile {
            db,
            index,
            account: account.clone(),
            service,
            token: stored.access_token.clone(),
            invalid: AtomicBool::new(false),
            synchronize: Mutex::new(()),
            hook_context: Mutex::default(),
            changed: Notify::new(),
            index_pending: Notify::new(),
            analysis_pending: Notify::new(),
        });
        if save {
            self.vault(move |v| v.replace(&stored)).await?;
        }
        *self.active.write().await = Some(Active::start(profile, self.services.clone()));
        Ok(account)
    }

    /// Local sign-out works offline. Report cloud revocation separately.
    pub(super) async fn logout(&self, library: Option<Id>) -> Result<bool> {
        let mut pending = self.login.lock().await;
        *pending = None;
        let mut active = self.active.write().await;
        if active.as_ref().map(|v| v.profile.account.library) != library {
            return Err(Error::Switched);
        }
        self.vault(|v| v.clear()).await?;
        let Some(old) = active.take() else {
            return Ok(true);
        };
        let service = old.profile.service.clone();
        let token = old.profile.token.clone();
        old.close().await;
        drop(active);
        Ok(service.logout(&token).await.is_ok())
    }
}
