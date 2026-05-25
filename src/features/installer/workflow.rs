//! Installer workflow concepts.
//!
//! These types make the current installer lifecycle explicit without changing
//! the existing runtime flow. `src/app.rs` and `src/ui.rs` still drive the
//! behavior through `UiMode` and direct method calls for now.

use crate::{
    app::UiMode,
    features::installer::state::{Backend, InstallerState},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkflowStage {
    PrepareTarget,
    RequestConfirmation,
    SubmitPassword,
    InstallStarted,
    PostInstallLauncherResolution,
    InstallFinished,
}

// Retained as planned installer action vocabulary for future feature-owned dispatch.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LauncherResolution {
    DetectExisting,
    PromptCreate,
    SkipCreate,
    CreateRequested,
}

// Retained as planned installer action vocabulary for future feature-owned dispatch.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallerAction {
    PrepareTarget,
    RequestConfirmation,
    SubmitPassword,
    ResolveLauncher(LauncherResolution),
}

// Retained as planned installer event vocabulary for future feature-owned reducers.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallerEvent {
    TargetPrepared { safe_to_install: bool },
    ConfirmationRequested,
    PasswordSubmitted,
    InstallStarted,
    LauncherResolutionRequested(LauncherResolution),
    InstallFinished { success: bool },
}

pub fn current_stage(
    mode: UiMode,
    backend: Backend,
    installer: &InstallerState,
) -> Option<WorkflowStage> {
    match mode {
        UiMode::PackagePrompt => Some(WorkflowStage::PrepareTarget),
        UiMode::Info if !installer.install_target.is_empty() => {
            Some(WorkflowStage::RequestConfirmation)
        }
        UiMode::SudoPrompt if matches!(backend, Backend::Deb | Backend::AptName) => {
            Some(WorkflowStage::SubmitPassword)
        }
        UiMode::Installing if matches!(backend, Backend::Deb | Backend::AptName) => {
            Some(WorkflowStage::InstallStarted)
        }
        UiMode::LauncherPrompt => Some(WorkflowStage::PostInstallLauncherResolution),
        UiMode::Done
            if !installer.install_target.is_empty() || installer.apt_package_name.is_some() =>
        {
            Some(WorkflowStage::InstallFinished)
        }
        _ => None,
    }
}
