//! Repos workflow concepts.
//!
//! These types make the current repos lifecycle explicit without changing the
//! existing runtime flow. `src/app.rs` and `src/ui.rs` still drive behavior
//! through `UiMode`, direct key handling, and direct method calls for now.

use crate::{
    app::UiMode,
    features::repos::state::{RepoAction, ReposState},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkflowStage {
    BrowseRepos,
    RequestAdd,
    RequestRemoveConfirmation,
    SubmitPassword,
    RepoActionStarted,
    RepoActionFinished,
}

// Retained as planned repos action vocabulary for future feature-owned dispatch.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReposAction {
    RequestAdd,
    RequestRemove(String),
    SubmitPassword(RepoAction),
}

// Retained as planned repos event vocabulary for future feature-owned reducers.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReposEvent {
    AddRequested,
    RemoveConfirmationRequested(String),
    PasswordSubmitted(RepoAction),
    RepoActionStarted(RepoAction),
    RepoActionFinished {
        success: bool,
        action: Option<RepoAction>,
    },
}

pub fn current_stage(mode: UiMode, repos: &ReposState) -> Option<WorkflowStage> {
    match mode {
        UiMode::ReposList => Some(WorkflowStage::BrowseRepos),
        UiMode::ReposAddPrompt => Some(WorkflowStage::RequestAdd),
        UiMode::ReposRemoveConfirm if repos.pending_remove.is_some() => {
            Some(WorkflowStage::RequestRemoveConfirmation)
        }
        UiMode::SudoPrompt
            if repos.pending.is_some()
                || repos.pending_remove.is_some()
                || !repos.input.trim().is_empty() =>
        {
            Some(WorkflowStage::SubmitPassword)
        }
        UiMode::Installing if repos.in_progress && repos.pending.is_some() => {
            Some(WorkflowStage::RepoActionStarted)
        }
        UiMode::Done if !repos.in_progress && repos.pending.is_none() => {
            Some(WorkflowStage::RepoActionFinished)
        }
        _ => None,
    }
}
