//! Domain rules shared by the personal daemon, desktop, agents and cloud.
//!
//! A store belongs to one authenticated person. Record identifiers are only
//! meaningful inside that person's store. They never authorize operations.

pub mod experience;
pub mod feedback;
pub mod formation;
pub mod knowledge;
pub mod recall;
pub mod record;
pub mod retention;
pub mod salience;
pub mod sync;
pub mod text;
pub mod world;

use sha2::{Digest, Sha256};

pub use uuid::Uuid as Id;

/// A server or local wall-clock timestamp, in Unix milliseconds. Elapsed
/// retrieval time is always measured separately with a monotonic clock.
pub type Timestamp = i64;

/// Length-prefix every part so concatenation and delimiter choices cannot
/// alias two source events. Re-reading on another machine gives the same id.
pub fn stable_id(namespace: &str, parts: &[&str]) -> Id {
    let mut hash = Sha256::new();
    for part in std::iter::once(&namespace).chain(parts) {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&hash.finalize()[..16]);
    uuid::Builder::from_custom_bytes(bytes).into_uuid()
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RuleError {
    #[error("invalid {0}")]
    Invalid(&'static str),
    #[error("the version changed, reload to review the changes")]
    StaleRevision,
    #[error("the operation is not valid in the current state")]
    InvalidTransition,
    #[error("this source is no longer available")]
    SourceUnavailable,
    #[error("an observation cannot serve as its own feedback target")]
    InvalidTarget,
}
