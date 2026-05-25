//! Apps feature boundary.
//!
//! The current apps runtime still flows through `src/app.rs` and `src/ui.rs`.
//! This module establishes the structural home for apps-owned concepts so
//! future extraction can proceed incrementally.

pub mod discovery;
pub mod state;

pub use discovery::{discover_system_apps, DiscoveryStats};
pub use state::{AppsState, DiscoveredApp, DiscoveredSource};
