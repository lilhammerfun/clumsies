//! Candidate generation, independent of source verification. Expand via
//! prior evidence as well as the user's original goal, even for a two-word
//! rejection that contains no useful search terms.
use super::{
    Result,
    context::Context,
    store::{self, Connection},
};
use clumsies_memory::{Id, feedback::Response, recall::Request};
use std::{collections::HashSet, time::Instant};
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
         AND descriptive=false AND (application='all_projects' OR application=$1)
         ORDER BY changed DESC LIMIT 32",
        &[store::string(if c.focus.projects.is_empty() {
            "unbound"
        } else {
            "all_projects"
        })],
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

pub(super) fn entities(
    conn: &mut Connection,
    req: &Request,
    c: &Context,
    until: Instant,
) -> Result<Vec<Hint>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    if c.focus.ambiguous {
        return Ok(out);
    }
    if c.focus.across && c.focus.mentioned.is_empty() {
        for id in
            store::timeline::by_predicate(conn, None, &c.focus.requested, req.wants_history())?
        {
            out.push(Hint {
                id,
                version: None,
                boost: 0.78,
                explicit: true,
            });
        }
        return Ok(out);
    }
    let predicates = if c.focus.indirect {
        &c.focus.links
    } else {
        &c.focus.requested
    };
    let mut targets = c.focus.mentioned.iter().copied().collect::<Vec<_>>();
    if !c.focus.indirect && !c.focus.across {
        targets.extend(c.focus.projects.iter().copied());
        targets.extend(c.focus.illustrations.iter().copied());
    }
    let fallback = (!c.focus.indirect
        && !c.focus.across
        && c.focus.mentioned.is_empty()
        && !c.focus.overview(&c.goal.to_lowercase())
        && c.record.response == Response::Normal
        && !req.wants_history())
    .then(|| c.focus.fallback_terms(&c.goal));
    for entity in targets.into_iter().take(8) {
        if Instant::now() >= until {
            break;
        }
        let mut ids =
            store::timeline::by_predicate(conn, Some(entity), predicates, req.wants_history())?;
        if Instant::now() >= until {
            break;
        }
        let limit = if ids.is_empty() { 64 } else { 16 };
        let recent = if let Some(terms) = &fallback {
            store::entities::contextual(conn, entity, terms, limit)?
        } else {
            store::entities::statements(conn, entity, req.wants_history())?
        };
        ids.extend(recent.into_iter().take(limit));
        if req.has_snapshot() && Instant::now() < until {
            ids.extend(store::timeline::former(conn, entity)?);
        }
        // Familiarity only orders verified candidates from competing cues.
        // It cannot satisfy a missing condition or license a historical claim.
        let familiarity = if c.focus.mentioned.len() > 1
            && !req.wants_history()
            && c.focus.mentioned.contains(&entity)
            && !ids.is_empty()
            && Instant::now() < until
        {
            store::attention::familiarity(conn, entity, c.record.at)?
        } else {
            0.
        };
        for id in ids {
            if seen.insert(id) {
                out.push(Hint {
                    id,
                    version: None,
                    boost: 0.72 + 0.12 * familiarity,
                    explicit: true,
                });
            }
            if out.len() == 64 {
                return Ok(out);
            }
        }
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
    until: Instant,
) -> Result<Vec<Hint>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &id in c.previous_sources.iter().chain(selected).take(8) {
        if Instant::now() >= until {
            break;
        }
        let mut ids = store::outgoing(conn, id, &["in_experience", "summarizes", "cites"])?;
        if Instant::now() >= until {
            break;
        }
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
            if Instant::now() >= until {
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

/// Expand a verified fact through an actual participant in HawDB. The
/// occurrence of a project in a qualifier or a tool transcript is not a path.
pub(super) fn follow(
    conn: &mut Connection,
    focus: &mut crate::personal::world::Focus,
    hits: &[clumsies_memory::recall::Hit],
    until: Instant,
) -> Result<()> {
    if !focus.indirect {
        return Ok(());
    }
    for hit in hits.iter().take(8) {
        if Instant::now() >= until || focus.paths.len() >= 4 {
            break;
        }
        let Some(claim) = hit.claim.as_deref() else {
            continue;
        };
        if claim.is_instruction()
            || !matches!(
                hit.validity,
                Some(
                    clumsies_memory::knowledge::Validity::Active
                        | clumsies_memory::knowledge::Validity::Superseded
                )
            )
            || hit.via.is_some()
            || !claim
                .participants
                .iter()
                .any(|p| focus.mentioned.contains(&p.entity.id()))
        {
            continue;
        }
        let linked = store::outgoing(conn, hit.reference.id, &["entity:subject", "entity:object"])?;
        for p in &claim.participants {
            let id = p.entity.id();
            if p.entity.kind != "project" || !matches!(p.role.as_str(), "subject" | "object") {
                continue;
            }
            // The selected revision supplies the role. A corrected claim
            // can legitimately have a different current endpoint in HawDB.
            if focus.paths.len() < 4
                && Instant::now() < until
                && (linked.contains(&id)
                    || (hit.historical
                        && store::timeline::was_participant(conn, hit.reference.id, id)?))
            {
                focus.paths.entry(id).or_insert(hit.reference);
            }
        }
    }
    Ok(())
}

pub(super) fn connected(
    conn: &mut Connection,
    c: &Context,
    snapshot: bool,
    until: Instant,
) -> Result<Vec<Hint>> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let fallback = (!snapshot && c.record.response == Response::Normal)
        .then(|| c.focus.fallback_terms(&c.goal));
    for &project in c.focus.paths.keys() {
        if Instant::now() >= until {
            break;
        }
        let mut ids =
            store::timeline::by_predicate(conn, Some(project), &c.focus.requested, snapshot)?;
        let limit = if ids.is_empty() { 32 } else { 8 };
        if snapshot && Instant::now() < until {
            ids.extend(store::timeline::former(conn, project)?);
        }
        if Instant::now() >= until {
            break;
        }
        let recent = if let Some(terms) = &fallback {
            store::entities::contextual(conn, project, terms, limit)?
        } else {
            store::entities::statements(conn, project, snapshot)?
        };
        ids.extend(recent.into_iter().take(limit));
        for id in ids {
            if !seen.insert(id) {
                continue;
            }
            out.push(Hint {
                id,
                version: None,
                boost: 0.65,
                explicit: true,
            });
            if out.len() == 32 {
                return Ok(out);
            }
        }
    }
    Ok(out)
}
