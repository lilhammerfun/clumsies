//! A single lookup owns the clock, verified results and the list of stages.
//! Cancellation drops only the in-flight operation. Already verified results
//! remain usable until the final permission/version check.
use super::{
    Error, Result,
    context::Context,
    selection::{self, Hint},
    store::{self, Store},
    verify::{self, Scope},
};
use crate::personal::index::Index;
use clumsies_bridge::settings::Preferences;
use clumsies_memory::{
    Id,
    feedback::Response,
    recall::{Hit, Outcome, Representation, Request, Stage, StopReason},
    text,
};
use std::{
    collections::{BTreeSet, HashSet},
    time::{Duration, Instant},
};

#[derive(Clone)]
pub(super) struct Run {
    ctx: Context,
    req: Request,
    prefs: Preferences,
    started: Instant,
    until: Instant,
    terms: BTreeSet<String>,
    seen: HashSet<Id>,
    ranked: Vec<(f64, Hit)>,
    missing: Vec<String>,
}

impl Run {
    pub fn new(ctx: Context, req: Request, prefs: Preferences, started: Instant) -> Self {
        let until = started + Duration::from_millis(u64::from(ctx.record.allowance.allowance_ms));
        let terms = text::terms(&ctx.cues);
        Self {
            ctx,
            req,
            prefs,
            started,
            until,
            terms,
            seen: HashSet::new(),
            ranked: Vec::new(),
            missing: Vec::new(),
        }
    }
    fn scope(&self) -> Scope<'_> {
        Scope {
            goal: &self.ctx.goal,
            experience: self.ctx.record.experience,
            history: self.req.wants_history(),
            quotes: self.prefs.quote_originals && self.req.wants_original(),
            target: self.req.target,
        }
    }

    pub async fn execute(mut self, db: &Store, index: &Index) -> Result<(Outcome, Vec<u8>)> {
        let mode = self.ctx.record.response;
        let reason = if let Some(skip) = StopReason::skipped(mode) {
            skip
        } else if Instant::now() >= self.until {
            StopReason::Deadline
        } else {
            match tokio::time::timeout_at(self.until.into(), self.retrieve(db, index)).await {
                Err(_) => StopReason::Deadline,
                Ok(Err(Error::Integrity | Error::Storage(_))) => {
                    self.missing.push("部分记忆暂时无法读取。".into());
                    StopReason::Unavailable
                }
                Ok(Err(other)) => return Err(other),
                Ok(Ok(())) if Instant::now() > self.until => StopReason::Deadline,
                Ok(Ok(())) if self.ranked.is_empty() => StopReason::NoMatch,
                Ok(Ok(())) => StopReason::Sufficient,
            }
        };
        if reason == StopReason::Deadline {
            self.missing.push("已到本次查找时限，可能缺少依据。".into());
        }
        if self.req.wants_original() && !self.ranked.iter().any(|(_, h)| h.verbatim) {
            self.missing.push(
                if self.prefs.quote_originals {
                    "未核实到可引用的原文，摘要不能作为原话。"
                } else {
                    "未允许智能体读取原文。"
                }
                .into(),
            );
        }
        self.ctx.record.reason = reason;
        self.ctx.record.elapsed_us = self.started.elapsed().as_micros() as u64;
        self.sort();
        let limit = if mode == Response::Expand { 8 } else { 5 };
        let hits = self
            .ranked
            .into_iter()
            .take(limit)
            .map(|(_, h)| h)
            .collect();
        Ok((
            Outcome {
                record: self.ctx.record,
                hits,
                missing: self.missing,
            },
            self.ctx.fingerprint,
        ))
    }

    /// Publish the results of each completed stage before starting the next.
    /// A slow graph walk cannot erase a verified direct match at the deadline.
    async fn stage_read(
        &mut self,
        db: &Store,
        read: impl FnOnce(&mut Run, &mut store::Connection) -> Result<()> + Send + 'static,
    ) -> Result<()> {
        if Instant::now() >= self.until {
            return Ok(());
        }
        let mut local = self.clone();
        *self = db
            .read(move |conn| {
                if Instant::now() < local.until {
                    read(&mut local, conn)?;
                }
                Ok(local)
            })
            .await?;
        Ok(())
    }

    fn sufficient(&self) -> bool {
        if self.req.wants_original() {
            return self.ranked.iter().any(|(_, hit)| hit.verbatim);
        }
        if self.req.wants_history() {
            return false;
        }
        self.ranked.iter().any(|(score, hit)| {
            *score > 2.75
                && hit.reference.form == Representation::Knowledge
                && (self.ctx.record.response != Response::Expand
                    || !self.ctx.previous_sources.contains(&hit.reference.id))
                && (self.req.target == Some(hit.reference.id)
                    || hit.scope.as_deref() != Some("通用")
                    || text::relevance(&self.terms, &hit.text) > 0.)
        })
    }

    async fn retrieve(&mut self, db: &Store, index: &Index) -> Result<()> {
        let expand = self.ctx.record.response == Response::Expand;
        self.stage_read(db, |run, conn| {
            let primary = selection::primary(conn, &run.req, &run.ctx)?;
            run.consider(conn, primary, "constraints")
        })
        .await?;
        if !expand && self.sufficient() {
            return Ok(());
        }
        self.stage_read(db, |run, conn| {
            let lexical = selection::keywords(conn, &run.ctx)?;
            run.consider(conn, lexical, "keywords")
        })
        .await?;
        if expand || self.req.wants_history() {
            self.stage_read(db, |run, conn| {
                let neighbors =
                    selection::neighbors(conn, &run.ctx, &run.ctx.record.examined, run.until)?;
                run.consider(conn, neighbors, "evidence")
            })
            .await?;
        }
        if self.req.wants_original() {
            self.stage_read(db, |run, conn| run.quotes(conn)).await?;
        }
        if self.sufficient() {
            return Ok(());
        }
        let remaining = self.until.saturating_duration_since(Instant::now());
        if remaining > Duration::from_millis(4) {
            // Reserve time to re-read candidates. Never wait for a busy index.
            let until = self.until - Duration::from_millis(3);
            let use_model = self.prefs.local_models && remaining >= Duration::from_millis(12);
            if let Some(results) = index
                .search(self.ctx.cues.clone(), expand, use_model, until)
                .await
            {
                let hints = results
                    .into_iter()
                    .map(|h| Hint {
                        id: h.id,
                        version: Some(h.version),
                        boost: if h.neighbor {
                            0.2
                        } else {
                            h.score.clamp(0., 1.) * 0.45
                        },
                        explicit: false,
                    })
                    .collect();
                self.stage_read(db, move |run, conn| run.consider(conn, hints, "graph"))
                    .await?;
                if self.req.wants_original() {
                    self.stage_read(db, |run, conn| run.quotes(conn)).await?;
                }
            }
        }
        if self.prefs.local_models
            && self.ranked.len() > 1
            && self.until.saturating_duration_since(Instant::now()) > Duration::from_millis(45)
        {
            self.sort();
            let docs = self
                .ranked
                .iter()
                .take(8)
                .map(|(_, h)| text::short(&h.text, 280))
                .collect::<Vec<_>>();
            if let Some(scores) = index
                .rerank(
                    text::short(&self.ctx.cues, 256),
                    docs,
                    self.until - Duration::from_millis(2),
                )
                .await
            {
                let count = scores.len();
                for ((score, _), extra) in self.ranked.iter_mut().zip(scores) {
                    *score += 0.55 / (1. + (-f64::from(extra)).exp());
                }
                self.stage("rerank", count);
            }
        }
        Ok(())
    }
    fn consider(
        &mut self,
        conn: &mut store::Connection,
        hints: Vec<Hint>,
        stage: &str,
    ) -> Result<()> {
        let before = self.ranked.len();
        for hint in hints {
            if Instant::now() >= self.until {
                break;
            }
            if self.seen.contains(&hint.id) || self.ctx.exclude_current == Some(hint.id) {
                continue;
            }
            self.ctx.record.examined.push(hint.id);
            let Some(v) = verify::candidate(conn, &self.scope(), hint.id, hint.version)? else {
                continue;
            };
            let id = v.hit.reference.id;
            if self.seen.contains(&id)
                || self.ctx.exclude_current == Some(id)
                || (!v.priority && self.req.exclude.contains(&id))
            {
                continue;
            }
            if hint.explicit
                && self.req.target != Some(id)
                && text::relevance(&self.terms, &v.searchable) == 0.
                && (self.req.wants_history() || !v.directly_applicable)
            {
                continue;
            }
            let previously_offered = self.ctx.previous_sources.contains(&id);
            let rejected = self.ctx.record.response == Response::Expand;
            let used = self
                .ctx
                .prior
                .as_ref()
                .and_then(|r| r.used.as_ref())
                .is_some_and(|used| used.contains(&v.hit.reference));
            let penalty = if rejected && previously_offered {
                if used { 1.4 } else { 0.8 }
            } else {
                0.
            };
            let score = verify::score(&v, &self.terms, hint.boost) - penalty;
            if Instant::now() <= self.until {
                self.seen.insert(id);
                self.ranked.push((score, v.hit));
            }
        }
        self.stage(stage, self.ranked.len() - before);
        Ok(())
    }

    fn quotes(&mut self, conn: &mut store::Connection) -> Result<()> {
        if !self.prefs.quote_originals {
            return Ok(());
        }
        self.sort();
        let targets = self
            .req
            .target
            .into_iter()
            .chain(
                self.ranked
                    .iter()
                    .flat_map(|(_, v)| v.sources.iter().copied()),
            )
            .take(24)
            .collect::<Vec<_>>();

        let mut count = 0;
        for id in targets {
            if Instant::now() >= self.until {
                break;
            }
            if let Some(hit) = verify::quote(conn, &self.scope(), id)?
                && Instant::now() <= self.until
                && self.seen.insert(hit.reference.id)
            {
                self.ranked.push((12. - f64::from(count), hit));
                count += 1;
                if count == 2 {
                    break;
                }
            }
        }
        self.stage("originals", count as usize);
        Ok(())
    }
    fn stage(&mut self, name: &str, count: usize) {
        self.ctx.record.stages.push(Stage {
            name: name.into(),
            elapsed_us: self.started.elapsed().as_micros() as u64,
            count,
        });
    }
    fn sort(&mut self) {
        self.ranked.sort_by(|(a, _), (b, _)| b.total_cmp(a));
    }
}
