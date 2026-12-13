//! Candidate generation, independent of source verification. Expand via
//! prior evidence as well as the user's original goal, even for a two-word
//! rejection that contains no useful search terms.
use super::{
    Result,
    context::Context,
    store::{self, Connection},
};
use clumsies_memory::{Id, feedback::Response, recall::Request};
use std::collections::HashSet;
use store::{Fields, Statements};

#[derive(Clone, Copy)]
pub(super) struct Hint {
    pub id: Id,
    pub version: Option<Id>,
    pub boost: f64,
    pub explicit: bool,
}

pub(super) fn primary(conn: &mut Connection, req: &Request, c: &Context) -> Result<Vec<Hint>> {
    let mut out = Vec::new();
    if let Some(id) = req.target {
        out.push(Hint {
            id,
            version: None,
            boost: 5.,
            explicit: false,
        });
    }
    if req.wants_history() {
        out.extend(c.previous_sources.iter().map(|id| Hint {
            id: *id,
            version: None,
            boost: 1.,
            explicit: false,
        }));
    }
    let rows = conn.rows(
        "SELECT id,version FROM records WHERE kind='knowledge'
         AND deleted=false AND status='active' AND explicit_rule=true
         ORDER BY changed DESC LIMIT 32",
        &[],
    )?;
    for row in rows {
        out.push(Hint {
            id: row.id("id")?,
            version: Some(row.id("version")?),
            boost: 0.,
            explicit: true,
        });
    }
    Ok(out)
}

pub(super) fn keywords(conn: &mut Connection, c: &Context) -> Result<Vec<Hint>> {
    let limit = if c.record.response == Response::Expand {
        48
    } else {
        16
    };
    Ok(store::keywords(conn, &c.cues, limit)?
        .into_iter()
        .enumerate()
        .map(|(i, id)| Hint {
            id,
            version: None,
            boost: 0.45 / (1. + i as f64 * 0.08),
            explicit: false,
        })
        .collect())
}

pub(super) fn neighbors(
    conn: &mut Connection,
    c: &Context,
    selected: &[Id],
    until: std::time::Instant,
) -> Result<Vec<Hint>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &id in c.previous_sources.iter().chain(selected).take(8) {
        if std::time::Instant::now() >= until {
            break;
        }
        let mut ids = store::outgoing(conn, id, &["in_experience", "summarizes", "cites"])?;
        ids.extend(store::incoming(
            conn,
            id,
            &[
                "in_experience",
                "summarizes",
                "qualified_by",
                "contradicted_by",
                "supported_by",
            ],
        )?);
        for root in ids.clone().into_iter().take(6) {
            if std::time::Instant::now() >= until {
                break;
            }
            ids.extend(store::incoming(
                conn,
                root,
                &[
                    "in_experience",
                    "summarizes",
                    "qualified_by",
                    "contradicted_by",
                    "supported_by",
                ],
            )?);
        }
        for key in ids {
            if seen.insert(key) {
                out.push(Hint {
                    id: key,
                    version: None,
                    boost: 0.38,
                    explicit: false,
                });
            }
            if out.len() == 32 {
                return Ok(out);
            }
        }
    }
    Ok(out)
}
