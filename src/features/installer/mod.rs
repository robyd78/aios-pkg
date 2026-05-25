//! Installer feature boundary.
//!
//! The current installer behavior still runs through `src/app.rs` and `src/ui.rs`.
//! This module establishes the structural home for installer-owned concepts so
//! future extraction can proceed incrementally.

pub mod state;
pub mod workflow;

pub use state::{Backend, InstallerState, PendingInstall};
