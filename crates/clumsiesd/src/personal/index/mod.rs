//! The native CJK index is always available. Rebuild only the hybrid
//! search projection, without holding a database lock during inference.
pub(super) mod codec;
mod engine;
pub(super) mod projection;

use super::{
    Error, Result,
    store::{self, Fields, Statements, Store, key},
};
use crate::search::models::{
    EMBEDDING_DIMENSIONS, FastEmbedSearchModels, SearchModelRuntimeStatus,
};
use clumsies_bridge::settings::IndexStatus;
use clumsies_memory::Id;
use engine::Engine;
use projection::Node;
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI64, Ordering},
    },
    time::Instant,
};
use tokio::sync::Semaphore;

#[derive(Debug, Clone, Copy)]
pub(super) struct Candidate {
    pub id: Id,
    pub version: Id,
    pub score: f64,
    pub neighbor: bool,
}

#[derive(Clone)]
pub(super) struct Index {
    db: Store,
    models: Arc<FastEmbedSearchModels>,
    state: Arc<State>,
}

struct State {
    engine: Mutex<Option<Engine>>,
    healthy: AtomicBool,
    rebuild: AtomicBool,
    cursor: AtomicI64,
    // Blocking jobs retain their permit if the originating request times out.
    // This bounds native work that has already started and cannot be cancelled.
    inference: Arc<Semaphore>,
    maintenance: Semaphore,
}
impl Index {
    pub fn new(db: Store, cache: PathBuf) -> Self {
        let models = Arc::new(FastEmbedSearchModels::new(cache));
        Self {
            db,
            models,
            state: Arc::new(State {
                engine: Mutex::new(None),
                healthy: AtomicBool::new(true),
                rebuild: AtomicBool::new(true),
                cursor: AtomicI64::new(0),
                inference: Arc::new(Semaphore::new(2)),
                maintenance: Semaphore::new(1),
            }),
        }
    }
    pub fn request_rebuild(&self) {
        self.state.rebuild.store(true, Ordering::Release);
    }

    pub async fn status(&self) -> Result<IndexStatus> {
        let pending = self
            .db
            .read(|tx| tx.count("SELECT count(*) AS n FROM index_queue", &[]))
            .await?;
        let status = self.models.status();
        let healthy = self.state.healthy.load(Ordering::Acquire);
        let enabled = self.db.settings().await?.values.local_models;
        let last_error = if !healthy {
            Some("检索索引暂时不可用，正在通过个人库查找。".into())
        } else if enabled && matches!(status, SearchModelRuntimeStatus::Failed) {
            Some("本地模型加载失败，仍可用关键词和关系查找。".into())
        } else {
            None
        };
        Ok(IndexStatus {
            pending,
            ready: self.state.cursor.load(Ordering::Acquire) < 0
                && healthy
                && pending == 0
                && !self.state.rebuild.load(Ordering::Acquire),
            models_ready: enabled && matches!(status, SearchModelRuntimeStatus::Ready),
            last_error,
        })
    }

    /// The profile task owns this future. No foreground operation downloads a model.
    pub async fn prepare_models(&self) -> Result<()> {
        if !self.db.settings().await?.values.local_models
            || matches!(
                self.models.status(),
                SearchModelRuntimeStatus::Ready | SearchModelRuntimeStatus::Preparing { .. }
            )
        {
            return Ok(());
        }
        let models = self.models.clone();
        tokio::task::spawn_blocking(move || models.prepare())
            .await
            .map_err(|_| Error::Integrity)?
            .map_err(|_| Error::Integrity)?;
        if self.db.settings().await?.values.local_models {
            self.request_rebuild();
        }
        Ok(())
    }

    /// Drain one bounded batch. A stale completion can only acknowledge its
    /// own version, so a later edit stays queued. False means no more work.
    pub async fn flush(&self) -> Result<bool> {
        let Ok(_guard) = self.state.maintenance.try_acquire() else {
            return Ok(false);
        };
        let reset = self.state.rebuild.swap(false, Ordering::AcqRel);
        let result = self.process(reset).await;
        self.state.healthy.store(result.is_ok(), Ordering::Release);
        if result.is_err() {
            self.request_rebuild();
        }
        result
    }

    async fn process(&self, reset: bool) -> Result<bool> {
        const BATCH: usize = 16;
        let cursor = if reset {
            0
        } else {
            self.state.cursor.load(Ordering::Acquire)
        };
        let rows = self
            .db
            .read(move |conn| {
                let limit = hawdb::Value::Int(BATCH as i64);
                if cursor >= 0 {
                    conn.rows(
                        "SELECT id,version,content,digest,compressed,seq FROM records
                     WHERE kind IN ('episode','knowledge') AND deleted=false AND seq>$1
                     ORDER BY seq LIMIT $2",
                        &[hawdb::Value::Int(cursor), limit],
                    )
                } else {
                    conn.rows(
                        "SELECT r.id,r.version,r.content,r.digest,r.compressed,r.seq
                     FROM index_queue q JOIN records r ON q.id=r.id AND q.version=r.version
                     ORDER BY q.seq LIMIT $1",
                        &[limit],
                    )
                }
            })
            .await?;
        if rows.is_empty() && cursor < 0 {
            return Ok(false);
        }
        let next = if cursor >= 0 && rows.len() == BATCH {
            rows.last().ok_or(Error::Integrity)?.int("seq")?
        } else {
            -1
        };
        let use_models = matches!(self.models.status(), SearchModelRuntimeStatus::Ready)
            && self.db.settings().await?.values.local_models;
        let state = self.state.clone();
        let models = self.models.clone();
        let completed = tokio::task::spawn_blocking(move || -> Result<Vec<(Id, Id)>> {
            let mut nodes = Vec::new();
            for row in rows {
                let document = store::decode(&row)?;
                nodes.push(Node::from_document(&document));
            }
            let texts = nodes
                .iter()
                .filter(|n| !n.content.is_empty())
                .map(|n| n.content.clone())
                .collect::<Vec<_>>();
            let mut embeddings = if use_models && !texts.is_empty() {
                let values = models
                    .embed_passages(&texts)
                    .map_err(|_| Error::Integrity)?;
                if values.len() != texts.len()
                    || values.iter().any(|v| v.len() != EMBEDDING_DIMENSIONS)
                {
                    return Err(Error::Integrity);
                }
                values.into_iter()
            } else {
                Vec::new().into_iter()
            };
            if reset {
                let mut engine = state.engine.lock().map_err(|_| Error::Integrity)?;
                *engine = Some(Engine::new());
            }
            let mut completed = Vec::new();
            for node in nodes {
                let mut engine = state.engine.lock().map_err(|_| Error::Integrity)?;
                let engine = engine.as_mut().ok_or(Error::Integrity)?;
                let embedding = if node.content.is_empty() {
                    None
                } else {
                    embeddings.next()
                };
                let key = (node.id, node.version);
                engine
                    .apply(node, embedding)
                    .map_err(|_| Error::Integrity)?;
                completed.push(key);
            }
            Ok(completed)
        })
        .await
        .map_err(|_| Error::Integrity)??;
        let more = cursor >= 0 || completed.len() == BATCH;
        self.db
            .write(move |tx| {
                for (id, version) in completed {
                    tx.exec(
                        "DELETE FROM index_queue WHERE id=$1 AND version=$2",
                        &[key(id), key(version)],
                    )?;
                }
                Ok(())
            })
            .await?;
        self.state.cursor.store(next, Ordering::Release);
        Ok(more)
    }

    pub async fn search(
        &self,
        query: String,
        expand: bool,
        semantic: bool,
        until: Instant,
    ) -> Option<Vec<Candidate>> {
        if !self.state.healthy.load(Ordering::Acquire) || self.state.rebuild.load(Ordering::Acquire)
        {
            return None;
        }
        let permit = self.state.inference.clone().try_acquire_owned().ok()?;
        let models = self.models.clone();
        let state = self.state.clone();
        let encoded = query.clone();
        let (vector, permit) = tokio::time::timeout_at(
            until.into(),
            tokio::task::spawn_blocking(move || {
                let vector = if semantic
                    && Instant::now() < until
                    && matches!(models.status(), SearchModelRuntimeStatus::Ready)
                {
                    models
                        .embed_query(&encoded)
                        .ok()
                        .filter(|v| v.len() == EMBEDDING_DIMENSIONS)
                } else {
                    None
                };
                (vector, permit)
            }),
        )
        .await
        .ok()?
        .ok()?;
        if Instant::now() >= until {
            return None;
        }
        // A native graph traversal can outlive its caller. Pin an immutable
        // HawDB read view, then release the writer before ranking candidates.
        let snapshot = tokio::time::timeout_at(
            until.into(),
            self.db.access(|db| Ok(db.begin_read_transaction()?)),
        )
        .await
        .ok()?
        .ok()?;
        tokio::time::timeout_at(
            until.into(),
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                if Instant::now() >= until {
                    return None;
                }
                state
                    .engine
                    .try_lock()
                    .ok()?
                    .as_mut()?
                    .search(&snapshot, &query, vector, expand)
                    .ok()
            }),
        )
        .await
        .ok()?
        .ok()?
    }

    pub async fn rerank(
        &self,
        query: String,
        docs: Vec<String>,
        until: Instant,
    ) -> Option<Vec<f32>> {
        if !matches!(self.models.status(), SearchModelRuntimeStatus::Ready) {
            return None;
        }
        let permit = self.state.inference.clone().try_acquire_owned().ok()?;
        let models = self.models.clone();
        tokio::time::timeout_at(
            until.into(),
            tokio::task::spawn_blocking(move || {
                let _permit = permit;
                if Instant::now() >= until {
                    return None;
                }
                models
                    .rerank(&query, &docs)
                    .ok()
                    .filter(|v| v.len() == docs.len())
            }),
        )
        .await
        .ok()?
        .ok()?
    }
}
