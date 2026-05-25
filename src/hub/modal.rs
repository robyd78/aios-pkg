//! Hub modal concepts.
//!
//! Modal behavior still lives in `src/ui.rs` and `src/app.rs`, but modal type
//! ownership now lives here so future extraction has one clear landing zone.

use crate::app::UiMode;

/// Top-level modal categories currently used by the product.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubModalKind {
    SudoPrompt,
    UninstallChoice,
    UpdatesList,
    UpdatesConfirmAll,
    ExitConfirm,
    FilePicker,
    LauncherPrompt,
    ReposAddPrompt,
    ReposRemoveConfirm,
}

pub fn kind_for_mode(mode: UiMode) -> Option<HubModalKind> {
    match mode {
        UiMode::SudoPrompt => Some(HubModalKind::SudoPrompt),
        UiMode::UninstallChoice => Some(HubModalKind::UninstallChoice),
        UiMode::UpdatesList => Some(HubModalKind::UpdatesList),
        UiMode::UpdatesConfirmAll => Some(HubModalKind::UpdatesConfirmAll),
        UiMode::ExitConfirm => Some(HubModalKind::ExitConfirm),
        UiMode::FilePicker => Some(HubModalKind::FilePicker),
        UiMode::LauncherPrompt => Some(HubModalKind::LauncherPrompt),
        UiMode::ReposAddPrompt => Some(HubModalKind::ReposAddPrompt),
        UiMode::ReposRemoveConfirm => Some(HubModalKind::ReposRemoveConfirm),
        _ => None,
    }
}

pub fn is_modal_mode(mode: UiMode) -> bool {
    kind_for_mode(mode).is_some()
}
