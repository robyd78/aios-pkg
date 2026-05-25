//! Updates workflow concepts.
//!
//! These types make the current updates lifecycle explicit without changing the
//! existing runtime flow. `src/app.rs` and `src/ui.rs` still drive behavior
//! through `UiMode`, direct key handling, and direct method calls for now.

use crate::{
    app::UiMode,
    features::updates::state::{UpdateAction, UpdatesState},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkflowStage {
    RequestRefresh,
    ReviewAvailableUpdates,
    ConfirmUpgradeAll,
    SubmitPassword,
    UpdateStarted,
    UpdateFinished,
}

// Retained as planned updates action vocabulary for future feature-owned dispatch.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdatesAction {
    RequestRefresh,
    OpenReviewList,
    ConfirmUpgradeAll,
    SubmitPassword(UpdateAction),
}

// Retained as planned updates event vocabulary for future feature-owned reducers.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdatesEvent {
    RefreshRequested,
    ReviewListOpened,
    UpgradeAllConfirmationRequested,
    PasswordSubmitted(UpdateAction),
    UpdateStarted(UpdateAction),
    UpdateFinished {
        success: bool,
        action: Option<UpdateAction>,
    },
}

pub fn current_stage(mode: UiMode, updates: &UpdatesState) -> Option<WorkflowStage> {
    match mode {
        UiMode::Updates
            if updates.in_progress && matches!(updates.action, Some(UpdateAction::Check)) =>
        {
            Some(WorkflowStage::UpdateStarted)
        }
        UiMode::Updates => Some(WorkflowStage::RequestRefresh),
        UiMode::UpdatesList => Some(WorkflowStage::ReviewAvailableUpdates),
        UiMode::UpdatesConfirmAll => Some(WorkflowStage::ConfirmUpgradeAll),
        UiMode::SudoPrompt if updates.action.is_some() || updates.quiet => {
            Some(WorkflowStage::SubmitPassword)
        }
        UiMode::Updating => Some(WorkflowStage::UpdateStarted),
        UiMode::Done
            if updates.action.is_none() && (updates.checked || updates.last_error.is_some()) =>
        {
            Some(WorkflowStage::UpdateFinished)
        }
        _ => None,
    }
}
