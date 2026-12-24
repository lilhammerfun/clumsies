//! Each profile owns its worker set. Durable queue entries survive
//! cancellation, while model results are revalidated after completion.
use super::{Active, Arc, Error, JoinSet, Ordering, Profile, Result, Services};
use tokio::time::{Duration, sleep};

impl Active {
    pub(super) fn start(profile: Arc<Profile>, services: Services) -> Self {
        let mut workers = JoinSet::new();
        workers.spawn(profile.clone().maintain_index());
        workers.spawn(profile.clone().maintain_models());
        workers.spawn(profile.clone().maintain_cloud());
        workers.spawn(profile.clone().maintain_capacity());
        if services.background_judge() {
            let mut feedback = services.clone();
            feedback.extractor = None;
            workers.spawn(profile.clone().review_feedback(feedback));
        }
        let mut active = Self {
            profile,
            workers,
            services,
            extraction: JoinSet::new(),
            verified: Default::default(),
        };
        active.start_extraction();
        active
    }

    pub(super) fn start_extraction(&mut self) {
        if self.services.extractor.is_some() {
            self.extraction
                .spawn(self.profile.clone().analyze(self.services.clone()));
        }
    }

    pub(super) async fn close(mut self) {
        self.extraction.shutdown().await;
        self.workers.shutdown().await;
        // Blocking commits that started before cancellation keep their mutex.
        // Cross that barrier before opening another handle to the same file.
        let _ = self.profile.db.access(|_| Ok(())).await;
        let _ = tokio::task::spawn_blocking(move || drop(self)).await;
    }
}

impl Profile {
    pub(super) async fn sync(&self) -> Result<bool> {
        let _permit = self.synchronize.lock().await;
        if self.expired() {
            return Err(Error::SignedOut);
        }
        if !self.db.settings().await?.values.sync {
            return Err(Error::Denied);
        }
        let result = self.service.synchronize(&self.db, &self.token).await;
        if let Err(Error::Service(problem)) = &result
            && problem.code == "unauthorized"
        {
            self.invalid.store(true, Ordering::Release);
        }
        self.index_pending.notify_one();
        result
    }

    async fn maintain_cloud(self: Arc<Self>) {
        while !self.expired() {
            let wait = match self.sync().await {
                Ok(true) | Err(Error::Denied) => 30,
                Ok(false) => 1,
                Err(error) => {
                    tracing::warn!(code=%error.problem().code,"personal sync deferred");
                    60
                }
            };
            tokio::select! {
                _=sleep(Duration::from_secs(wait))=>{},
                _=self.changed.notified()=>sleep(Duration::from_millis(700)).await,
            }
        }
    }

    async fn maintain_index(self: Arc<Self>) {
        while !self.expired() {
            match self.index.flush().await {
                Ok(true) => tokio::task::yield_now().await,
                Ok(false) => self.index_pending.notified().await,
                Err(error) => {
                    tracing::warn!(code=%error.problem().code,"index refresh deferred");
                    sleep(Duration::from_secs(20)).await;
                }
            }
        }
    }

    async fn maintain_models(self: Arc<Self>) {
        while !self.expired() {
            if let Err(error) = self.index.prepare_models().await {
                tracing::warn!(code=%error.problem().code,"local model unavailable");
                sleep(Duration::from_secs(120)).await;
            } else {
                self.index_pending.notify_one();
                sleep(Duration::from_secs(10)).await;
            }
        }
    }

    async fn review_feedback(self: Arc<Self>, services: Services) {
        while let Some(job) = self.db.reviews.next().await {
            if self.expired() {
                break;
            }
            match services.review(&self.db, job).await {
                Ok(true) => {
                    self.changed.notify_one();
                    self.index_pending.notify_one();
                }
                Ok(false) => {}
                Err(error) => tracing::debug!(code=%error.problem().code, "kept local feedback"),
            }
        }
    }

    async fn analyze(self: Arc<Self>, services: Services) {
        while !self.expired() {
            match services.extract_next(&self.db, Some(&self.index)).await {
                Ok(true) => {
                    self.changed.notify_one();
                    self.index_pending.notify_one();
                    continue;
                }
                Ok(false) => {}
                Err(error) => tracing::warn!(code=%error.problem().code,"analysis queue deferred"),
            }
            tokio::select! {
                _=sleep(Duration::from_secs(15))=>{},
                _=self.analysis_pending.notified()=>{},
            }
        }
    }

    async fn maintain_capacity(self: Arc<Self>) {
        let mut cursor = 0;
        loop {
            sleep(Duration::from_secs(60)).await;
            if self.expired() {
                break;
            }
            match self.db.sweep(&self.index, cursor).await {
                Ok(next) => cursor = next,
                Err(error) => tracing::warn!(code=%error.problem().code,"retention check deferred"),
            }
        }
    }
}
