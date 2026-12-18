//! A single personal library. Host observations, user edits and cloud merges
//! share the same transaction boundary and can never select an organization.
mod analysis;
mod changes;
mod cloud;
mod error;
mod http;
mod identity;
mod index;
mod learning;
mod observation;
mod reading;
mod recall;
mod runtime;
pub use runtime::Daemon;
mod store;
#[cfg(test)]
mod tests;
mod world;

use chrono::Utc;
use clumsies_memory::Timestamp;
use error::{Error, Result};

fn now() -> Timestamp {
    Utc::now().timestamp_millis()
}
