//! Hub shell-level actions.
//!
//! This is a future-facing landing zone for explicit shell actions. It does not
//! introduce a dispatcher yet and does not change current runtime behavior.

use crate::hub::{modal::HubModalKind, router::TopTab};

/// Minimal shell actions that already fit the current product shape.
///
/// Retained as planned shell action boundary vocabulary for future dispatch.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubAction {
    NavigateTo(TopTab),
    OpenModal(HubModalKind),
    CloseModal,
    TriggerSearch,
    DismissNotification,
}
