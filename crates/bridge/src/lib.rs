//! Personal desktop and CLI contracts. The owner is selected by the daemon.
//! An expected library id guards a UI or host left open across an account switch.

pub mod api;
pub mod hosts;
pub mod ipc;
pub mod library;
pub mod session;
pub mod settings;
