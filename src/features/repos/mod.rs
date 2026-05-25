//! Repos feature boundary.
//!
//! The current repos runtime still flows through `src/app.rs` and `src/ui.rs`.
//! This module establishes the structural home for repos-owned concepts so
//! future extraction can proceed incrementally.

pub mod state;
pub mod workflow;

pub use state::{RepoAction, RepoListItem, RepoRemoveImpact, ReposState};
