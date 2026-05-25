use crossterm::event::KeyCode;

use crate::services::wayfire_config::{
    AnimationPreview, CubePreview, SnapshotValue, WayfireConfigService, WayfireConfigSnapshot,
    WayfireConfigStatus, WobblyPreview, WorkspaceSpeedPreset, WorkspaceSpeedPreview,
    WorkspaceWraparoundPreview,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WayfireSettingsDialog {
    None,
    ConfirmAnimations {
        target_enabled: bool,
        preview: AnimationPreview,
    },
    ConfirmWobbly {
        target_enabled: bool,
        preview: WobblyPreview,
    },
    ConfirmWorkspaceSpeed {
        target_preset: WorkspaceSpeedPreset,
        preview: WorkspaceSpeedPreview,
    },
    ConfirmWorkspaceWraparound {
        target_enabled: bool,
        preview: WorkspaceWraparoundPreview,
    },
    ConfirmCube {
        target_enabled: bool,
        preview: CubePreview,
    },
}

#[derive(Debug)]
pub struct WayfireSettingsState {
    pub snapshot: WayfireConfigSnapshot,
    pub status: String,
    pub selected_row: usize,
    pub dialog: WayfireSettingsDialog,
    service: WayfireConfigService,
}

impl Default for WayfireSettingsState {
    fn default() -> Self {
        let service = WayfireConfigService;
        let snapshot = service.snapshot();
        let status = status_for_snapshot(&snapshot);
        Self {
            snapshot,
            status,
            selected_row: 0,
            dialog: WayfireSettingsDialog::None,
            service,
        }
    }
}

impl WayfireSettingsState {
    pub fn enter_module(&mut self) {
        self.refresh();
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Option<String> {
        if !matches!(self.dialog, WayfireSettingsDialog::None) {
            return self.handle_dialog_key(code);
        }

        match code {
            KeyCode::Char('r') | KeyCode::Char('R') => Some(self.refresh()),
            KeyCode::Up | KeyCode::Char('k') => Some(self.select_previous()),
            KeyCode::Down | KeyCode::Char('j') => Some(self.select_next()),
            KeyCode::Enter => Some(self.open_selected_confirm()),
            _ => None,
        }
    }

    pub fn footer_hint(&self) -> &'static str {
        match self.dialog {
            WayfireSettingsDialog::None => {
                "Wayfire Settings: Up/Down = rows   Enter = change control   r = refresh   Esc = hub"
            }
            WayfireSettingsDialog::ConfirmAnimations { .. } => {
                "Window animations: Enter = apply   Esc = cancel"
            }
            WayfireSettingsDialog::ConfirmWobbly { .. } => {
                "Wobbly windows: Enter = apply   Esc = cancel"
            }
            WayfireSettingsDialog::ConfirmWorkspaceSpeed { .. } => {
                "Workspace switch speed: Left/Right = preset   Enter = apply   Esc = cancel"
            }
            WayfireSettingsDialog::ConfirmWorkspaceWraparound { .. } => {
                "Workspace wraparound: Enter = apply   Esc = cancel"
            }
            WayfireSettingsDialog::ConfirmCube { .. } => {
                "Cube workspace effect (Experimental): Enter = apply   Esc = cancel"
            }
        }
    }

    pub fn can_leave_module(&self) -> bool {
        matches!(self.dialog, WayfireSettingsDialog::None)
    }

    fn refresh(&mut self) -> String {
        self.snapshot = self.service.snapshot();
        self.status = status_for_snapshot(&self.snapshot);
        self.status.clone()
    }

    fn select_previous(&mut self) -> String {
        self.selected_row = self.selected_row.saturating_sub(1);
        self.selected_label()
    }

    fn select_next(&mut self) -> String {
        self.selected_row = (self.selected_row + 1).min(7);
        self.selected_label()
    }

    fn selected_label(&self) -> String {
        match self.selected_row {
            0 => "Selected Window animations.".to_string(),
            1 => "Selected Wobbly windows.".to_string(),
            2 => "Selected Workspace switch speed.".to_string(),
            3 => "Selected Workspace wraparound.".to_string(),
            4 => "Selected experimental Cube workspace effect.".to_string(),
            5 => "Selected read-only startup row: Waybar starts with desktop.".to_string(),
            6 => "Selected read-only startup row: Background starts with desktop.".to_string(),
            7 => "Selected read-only startup row: Notifications start with desktop.".to_string(),
            _ => "Selected Wayfire setting.".to_string(),
        }
    }

    fn open_selected_confirm(&mut self) -> String {
        match self.selected_row {
            0 => self.open_animation_confirm(),
            1 => self.open_wobbly_confirm(),
            2 => self.open_workspace_speed_confirm(),
            3 => self.open_workspace_wraparound_confirm(),
            4 => self.open_cube_confirm(),
            5..=7 => "This startup row is read-only for now.".to_string(),
            _ => "No Wayfire Settings row is selected.".to_string(),
        }
    }

    fn open_animation_confirm(&mut self) -> String {
        let Some(target_enabled) = self.animation_target() else {
            self.status = "Window animations state is unknown; refresh or inspect the config before applying.".to_string();
            return self.status.clone();
        };
        let preview = self.service.preview_window_animations(target_enabled);
        if !preview.status.can_apply() {
            self.status = format!(
                "Window animations cannot be changed yet. {}",
                preview.status.label()
            );
            return self.status.clone();
        }
        self.dialog = WayfireSettingsDialog::ConfirmAnimations {
            target_enabled,
            preview,
        };
        self.status = "Review Window animations change. Enter applies; Esc cancels.".to_string();
        self.status.clone()
    }

    fn open_wobbly_confirm(&mut self) -> String {
        let Some(target_enabled) = self.wobbly_target() else {
            self.status =
                "Wobbly windows state is unknown; refresh or inspect the config before applying."
                    .to_string();
            return self.status.clone();
        };
        let preview = self.service.preview_wobbly_windows(target_enabled);
        if !preview.status.can_apply() {
            self.status = format!(
                "Wobbly windows cannot be changed yet. {}",
                preview.status.label()
            );
            return self.status.clone();
        }
        self.dialog = WayfireSettingsDialog::ConfirmWobbly {
            target_enabled,
            preview,
        };
        self.status = "Review Wobbly windows change. Enter applies; Esc cancels.".to_string();
        self.status.clone()
    }

    fn open_workspace_speed_confirm(&mut self) -> String {
        let Some(target_preset) = self.workspace_speed_initial_target() else {
            self.status =
                "Workspace switch speed is unknown; refresh or inspect the config before applying."
                    .to_string();
            return self.status.clone();
        };
        let preview = self.service.preview_workspace_switch_speed(target_preset);
        if matches!(
            preview.status,
            crate::services::wayfire_config::WorkspaceSpeedApplyStatus::UnsupportedConfigState(_)
                | crate::services::wayfire_config::WorkspaceSpeedApplyStatus::ConfigMissing
        ) {
            self.status = format!(
                "Workspace switch speed cannot be changed yet. {}",
                preview.status.label()
            );
            return self.status.clone();
        }
        self.dialog = WayfireSettingsDialog::ConfirmWorkspaceSpeed {
            target_preset,
            preview,
        };
        self.status =
            "Review Workspace switch speed. Left/Right chooses; Enter applies; Esc cancels."
                .to_string();
        self.status.clone()
    }

    fn open_workspace_wraparound_confirm(&mut self) -> String {
        let Some(target_enabled) = self.workspace_wraparound_target() else {
            self.status =
                "Workspace wraparound is unknown; refresh or inspect the config before applying."
                    .to_string();
            return self.status.clone();
        };
        let preview = self.service.preview_workspace_wraparound(target_enabled);
        if !preview.status.can_apply() {
            self.status = format!(
                "Workspace wraparound cannot be changed yet. {}",
                preview.status.label()
            );
            return self.status.clone();
        }
        self.dialog = WayfireSettingsDialog::ConfirmWorkspaceWraparound {
            target_enabled,
            preview,
        };
        self.status = "Review Workspace wraparound change. Enter applies; Esc cancels.".to_string();
        self.status.clone()
    }

    fn open_cube_confirm(&mut self) -> String {
        let Some(target_enabled) = self.cube_target() else {
            self.status =
                "Experimental Cube state is unknown; refresh or inspect the config before applying."
                    .to_string();
            return self.status.clone();
        };
        let preview = self.service.preview_cube_workspaces(target_enabled);
        if !preview.status.can_apply() {
            self.status = format!(
                "Experimental Cube cannot be changed yet. {}",
                preview.status.label()
            );
            return self.status.clone();
        }
        self.dialog = WayfireSettingsDialog::ConfirmCube {
            target_enabled,
            preview,
        };
        self.status = "Review experimental Cube change. Enter applies; Esc cancels.".to_string();
        self.status.clone()
    }

    fn handle_dialog_key(&mut self, code: KeyCode) -> Option<String> {
        match code {
            KeyCode::Esc => {
                self.dialog = WayfireSettingsDialog::None;
                self.status = "Wayfire Settings change cancelled.".to_string();
                Some(self.status.clone())
            }
            KeyCode::Left | KeyCode::Char('h')
                if matches!(
                    self.dialog,
                    WayfireSettingsDialog::ConfirmWorkspaceSpeed { .. }
                ) =>
            {
                Some(self.adjust_workspace_speed(false))
            }
            KeyCode::Right | KeyCode::Char('l')
                if matches!(
                    self.dialog,
                    WayfireSettingsDialog::ConfirmWorkspaceSpeed { .. }
                ) =>
            {
                Some(self.adjust_workspace_speed(true))
            }
            KeyCode::Enter => Some(self.apply_dialog_confirm()),
            _ => None,
        }
    }

    fn apply_dialog_confirm(&mut self) -> String {
        match self.dialog {
            WayfireSettingsDialog::ConfirmAnimations { .. } => self.apply_animation_confirm(),
            WayfireSettingsDialog::ConfirmWobbly { .. } => self.apply_wobbly_confirm(),
            WayfireSettingsDialog::ConfirmWorkspaceSpeed { .. } => {
                self.apply_workspace_speed_confirm()
            }
            WayfireSettingsDialog::ConfirmWorkspaceWraparound { .. } => {
                self.apply_workspace_wraparound_confirm()
            }
            WayfireSettingsDialog::ConfirmCube { .. } => self.apply_cube_confirm(),
            WayfireSettingsDialog::None => "No Wayfire Settings change is pending.".to_string(),
        }
    }

    fn adjust_workspace_speed(&mut self, forward: bool) -> String {
        let WayfireSettingsDialog::ConfirmWorkspaceSpeed {
            target_preset,
            preview: _,
        } = self.dialog.clone()
        else {
            return "No Workspace switch speed change is pending.".to_string();
        };
        let next_preset = if forward {
            target_preset.next()
        } else {
            target_preset.previous()
        };
        let preview = self.service.preview_workspace_switch_speed(next_preset);
        self.dialog = WayfireSettingsDialog::ConfirmWorkspaceSpeed {
            target_preset: next_preset,
            preview,
        };
        self.status = format!(
            "Workspace switch speed target: {} ({} ms).",
            next_preset.label(),
            next_preset.duration_ms()
        );
        self.status.clone()
    }

    fn apply_animation_confirm(&mut self) -> String {
        let WayfireSettingsDialog::ConfirmAnimations { target_enabled, .. } = self.dialog.clone()
        else {
            return "No Wayfire Settings change is pending.".to_string();
        };
        match self.service.apply_window_animations(target_enabled) {
            Ok(result) => {
                self.dialog = WayfireSettingsDialog::None;
                self.snapshot = self.service.snapshot();
                let applied_state = if result.enabled { "On" } else { "Off" };
                self.status = format!(
                    "Applied Window animations: {applied_state}. Backup: {}. Restart/relogin may be needed.",
                    result.backup_path.display()
                );
                self.status.clone()
            }
            Err(err) => {
                self.dialog = WayfireSettingsDialog::None;
                self.snapshot = self.service.snapshot();
                self.status = format!("Window animations were not changed. {err}");
                self.status.clone()
            }
        }
    }

    fn apply_workspace_speed_confirm(&mut self) -> String {
        let WayfireSettingsDialog::ConfirmWorkspaceSpeed { target_preset, .. } =
            self.dialog.clone()
        else {
            return "No Wayfire Settings change is pending.".to_string();
        };
        match self.service.apply_workspace_switch_speed(target_preset) {
            Ok(result) => {
                self.dialog = WayfireSettingsDialog::None;
                self.snapshot = self.service.snapshot();
                self.status = format!(
                    "Applied Workspace switch speed: {} ({} ms). Backup: {}. Restart/relogin may be needed.",
                    result.preset.label(),
                    result.preset.duration_ms(),
                    result.backup_path.display()
                );
                self.status.clone()
            }
            Err(err) => {
                self.dialog = WayfireSettingsDialog::None;
                self.snapshot = self.service.snapshot();
                self.status = format!("Workspace switch speed was not changed. {err}");
                self.status.clone()
            }
        }
    }

    fn apply_workspace_wraparound_confirm(&mut self) -> String {
        let WayfireSettingsDialog::ConfirmWorkspaceWraparound { target_enabled, .. } =
            self.dialog.clone()
        else {
            return "No Wayfire Settings change is pending.".to_string();
        };
        match self.service.apply_workspace_wraparound(target_enabled) {
            Ok(result) => {
                self.dialog = WayfireSettingsDialog::None;
                self.snapshot = self.service.snapshot();
                let applied_state = if result.enabled { "On" } else { "Off" };
                self.status = format!(
                    "Applied Workspace wraparound: {applied_state}. Backup: {}. Restart/relogin may be needed.",
                    result.backup_path.display()
                );
                self.status.clone()
            }
            Err(err) => {
                self.dialog = WayfireSettingsDialog::None;
                self.snapshot = self.service.snapshot();
                self.status = format!("Workspace wraparound was not changed. {err}");
                self.status.clone()
            }
        }
    }

    fn apply_cube_confirm(&mut self) -> String {
        let WayfireSettingsDialog::ConfirmCube { target_enabled, .. } = self.dialog.clone() else {
            return "No Wayfire Settings change is pending.".to_string();
        };
        match self.service.apply_cube_workspaces(target_enabled) {
            Ok(result) => {
                self.dialog = WayfireSettingsDialog::None;
                self.snapshot = self.service.snapshot();
                let applied_state = if result.enabled { "On" } else { "Off" };
                self.status = format!(
                    "Applied experimental Cube workspace effect: {applied_state}. Backup: {}. Restart/relogin may be needed.",
                    result.backup_path.display()
                );
                self.status.clone()
            }
            Err(err) => {
                self.dialog = WayfireSettingsDialog::None;
                self.snapshot = self.service.snapshot();
                self.status = format!("Experimental Cube workspace effect was not changed. {err}");
                self.status.clone()
            }
        }
    }

    fn apply_wobbly_confirm(&mut self) -> String {
        let WayfireSettingsDialog::ConfirmWobbly { target_enabled, .. } = self.dialog.clone()
        else {
            return "No Wayfire Settings change is pending.".to_string();
        };
        match self.service.apply_wobbly_windows(target_enabled) {
            Ok(result) => {
                self.dialog = WayfireSettingsDialog::None;
                self.snapshot = self.service.snapshot();
                let applied_state = if result.enabled { "On" } else { "Off" };
                self.status = format!(
                    "Applied Wobbly windows: {applied_state}. Backup: {}. Restart/relogin may be needed.",
                    result.backup_path.display()
                );
                self.status.clone()
            }
            Err(err) => {
                self.dialog = WayfireSettingsDialog::None;
                self.snapshot = self.service.snapshot();
                self.status = format!("Wobbly windows were not changed. {err}");
                self.status.clone()
            }
        }
    }

    fn animation_target(&self) -> Option<bool> {
        match self.snapshot.window_animations {
            SnapshotValue::On => Some(false),
            SnapshotValue::Off => Some(true),
            SnapshotValue::Unknown => None,
        }
    }

    pub fn animation_action_label(&self) -> &'static str {
        match self.snapshot.window_animations {
            SnapshotValue::On => "Turn off",
            SnapshotValue::Off => "Turn on",
            SnapshotValue::Unknown => "Unavailable",
        }
    }

    fn wobbly_target(&self) -> Option<bool> {
        match self.snapshot.wobbly_windows {
            SnapshotValue::On => Some(false),
            SnapshotValue::Off => Some(true),
            SnapshotValue::Unknown => None,
        }
    }

    pub fn wobbly_action_label(&self) -> &'static str {
        match self.snapshot.wobbly_windows {
            SnapshotValue::On => "Turn off",
            SnapshotValue::Off => "Turn on",
            SnapshotValue::Unknown => "Unavailable",
        }
    }

    fn workspace_wraparound_target(&self) -> Option<bool> {
        match self.snapshot.workspace_wraparound {
            SnapshotValue::On => Some(false),
            SnapshotValue::Off => Some(true),
            SnapshotValue::Unknown => None,
        }
    }

    pub fn workspace_wraparound_action_label(&self) -> &'static str {
        match self.snapshot.workspace_wraparound {
            SnapshotValue::On => "Turn off",
            SnapshotValue::Off => "Turn on",
            SnapshotValue::Unknown => "Unavailable",
        }
    }

    fn cube_target(&self) -> Option<bool> {
        match self.snapshot.cube_workspaces {
            SnapshotValue::On => Some(false),
            SnapshotValue::Off => Some(true),
            SnapshotValue::Unknown => None,
        }
    }

    pub fn cube_action_label(&self) -> &'static str {
        match self.snapshot.cube_workspaces {
            SnapshotValue::On => "Turn off",
            SnapshotValue::Off => "Turn on",
            SnapshotValue::Unknown => "Unavailable",
        }
    }

    fn workspace_speed_initial_target(&self) -> Option<WorkspaceSpeedPreset> {
        match self.snapshot.workspace_switch_speed.duration_ms()? {
            150 => Some(WorkspaceSpeedPreset::Fast),
            300 => Some(WorkspaceSpeedPreset::Balanced),
            500 => Some(WorkspaceSpeedPreset::Smooth),
            duration if duration < 225 => Some(WorkspaceSpeedPreset::Fast),
            duration if duration < 400 => Some(WorkspaceSpeedPreset::Balanced),
            _ => Some(WorkspaceSpeedPreset::Smooth),
        }
    }
}

fn status_for_snapshot(snapshot: &WayfireConfigSnapshot) -> String {
    match &snapshot.status {
        WayfireConfigStatus::Loaded => format!(
            "Wayfire config snapshot loaded from {}.",
            snapshot.config_path.display()
        ),
        WayfireConfigStatus::Missing => format!(
            "Wayfire config was not found at {}.",
            snapshot.config_path.display()
        ),
        WayfireConfigStatus::Unreadable(reason) => {
            format!("Wayfire config could not be read: {reason}")
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::services::wayfire_config::{
        WayfireConfigStatus, WorkspaceSpeedPreset, WorkspaceSwitchSpeed,
    };

    use super::*;

    fn state_with_workspace_speed(speed: WorkspaceSwitchSpeed) -> WayfireSettingsState {
        let service = WayfireConfigService;
        let snapshot = WayfireConfigSnapshot {
            config_path: PathBuf::from("/tmp/wayfire.ini"),
            status: WayfireConfigStatus::Loaded,
            command_section_present: true,
            enabled_plugins: Vec::new(),
            autostart_entries: Vec::new(),
            window_animations: SnapshotValue::Unknown,
            wobbly_windows: SnapshotValue::Unknown,
            cube_workspaces: SnapshotValue::Unknown,
            focus_follows_pointer: SnapshotValue::Unknown,
            workspace_switch_duration: speed.duration_ms().map(|duration| duration.to_string()),
            workspace_switch_speed: speed,
            workspace_wraparound: SnapshotValue::Unknown,
            workspace_plugins: Vec::new(),
            blur_plugin_present: SnapshotValue::Unknown,
            waybar_autostart: SnapshotValue::Unknown,
            background_autostart: SnapshotValue::Unknown,
            notification_autostart: SnapshotValue::Unknown,
            reload_support: "Unknown".to_string(),
        };
        WayfireSettingsState {
            snapshot,
            status: "test".to_string(),
            selected_row: 0,
            dialog: WayfireSettingsDialog::None,
            service,
        }
    }

    #[test]
    fn workspace_speed_modal_opens_on_current_preset() {
        assert_eq!(
            state_with_workspace_speed(WorkspaceSwitchSpeed::Preset(WorkspaceSpeedPreset::Fast))
                .workspace_speed_initial_target(),
            Some(WorkspaceSpeedPreset::Fast)
        );
        assert_eq!(
            state_with_workspace_speed(WorkspaceSwitchSpeed::Preset(
                WorkspaceSpeedPreset::Balanced
            ))
            .workspace_speed_initial_target(),
            Some(WorkspaceSpeedPreset::Balanced)
        );
        assert_eq!(
            state_with_workspace_speed(WorkspaceSwitchSpeed::Preset(WorkspaceSpeedPreset::Smooth))
                .workspace_speed_initial_target(),
            Some(WorkspaceSpeedPreset::Smooth)
        );
    }

    #[test]
    fn workspace_speed_modal_uses_nearest_preset_for_custom_values() {
        assert_eq!(
            state_with_workspace_speed(WorkspaceSwitchSpeed::Custom(224))
                .workspace_speed_initial_target(),
            Some(WorkspaceSpeedPreset::Fast)
        );
        assert_eq!(
            state_with_workspace_speed(WorkspaceSwitchSpeed::Custom(225))
                .workspace_speed_initial_target(),
            Some(WorkspaceSpeedPreset::Balanced)
        );
        assert_eq!(
            state_with_workspace_speed(WorkspaceSwitchSpeed::Custom(399))
                .workspace_speed_initial_target(),
            Some(WorkspaceSpeedPreset::Balanced)
        );
        assert_eq!(
            state_with_workspace_speed(WorkspaceSwitchSpeed::Custom(400))
                .workspace_speed_initial_target(),
            Some(WorkspaceSpeedPreset::Smooth)
        );
    }
}
