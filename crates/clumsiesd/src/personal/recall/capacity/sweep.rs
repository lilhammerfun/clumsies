//! Rotate candidates in small batches. Age controls how often to recheck,
//! never the decision to release.

use super::{DAY, Fields, Index, Result, Statements, Store, key, now, store};
use hawdb::Value;

impl Store {
    pub async fn sweep(&self, index: &Index, after: i64) -> Result<i64> {
        let (next, job) = self
            .write(move |tx| {
                let prefs = store::settings(tx)?.values;
                if !prefs.observe
                    || !prefs.auto_release
                    || !prefs.sync
                    || !prefs.recall
                    || prefs.budget_ms.max_ms() == 0
                {
                    return Ok((0, None));
                }
                let at = now();
                tx.exec(
                    "DELETE FROM capacity WHERE measured_at < $1",
                    &[Value::Int(at - 30 * DAY)],
                )?;
                // A multi-device or stale account cannot authorize a global
                // release. Avoid running timed probes that cannot be used.
                if !super::single_device_confirmed(tx, at)? {
                    return Ok((0, None));
                }
                let mut next = 0;
                for row in tx.rows(
                    "SELECT id,version,seq FROM records
                     WHERE deleted=false AND seq>$1 AND changed<$2
                       AND kind IN ('original','episode','knowledge')
                     ORDER BY seq LIMIT 16",
                    &[Value::Int(after), Value::Int(at - DAY)],
                )? {
                    next = row.int("seq")?;
                    let id = row.id("id")?;
                    let sampled_today = tx.one(
                        "SELECT probe FROM capacity WHERE object_id=$1 AND measured_at>=$2 LIMIT 1",
                        &[key(id), Value::Int(at / DAY * DAY)],
                    )?;
                    if sampled_today.is_none() {
                        return Ok((next, Some((id, row.id("version")?))));
                    }
                }
                Ok((next, None))
            })
            .await?;
        if let Some((id, version)) = job
            && let Err(error) = self
                .probe(index, id, version, super::Probe::Maintenance)
                .await
        {
            tracing::debug!(code = %error.problem().code, "capacity evaluation skipped");
        }
        Ok(next)
    }
}
