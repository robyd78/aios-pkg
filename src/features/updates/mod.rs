//! Updates feature boundary.
//!
//! The current updates runtime still flows through `src/app.rs` and `src/ui.rs`.
//! This module establishes the structural home for updates-owned concepts so
//! future extraction can proceed incrementally.

pub mod state;
pub mod workflow;

pub use state::{UpdateAction, UpdatesState};
