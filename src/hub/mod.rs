//! Minimal AIOS Hub landing zone.
//!
//! This module establishes the first structural foundation for the future
//! AIOS Hub architecture without changing the current installer behavior.
//! The active runtime path remains `ui::run(...)` from `src/main.rs`.
//!
//! Near-term intent:
//! - keep current behavior unchanged
//! - provide a stable place for future shell-level extraction
//! - document the boundaries between shell, routing, and modal concerns

pub mod actions;
pub mod controls;
pub mod events;
pub mod launch;
pub mod modal;
pub mod modal_view;
pub mod router;
pub mod shell;
