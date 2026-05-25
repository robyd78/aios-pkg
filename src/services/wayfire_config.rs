//! Wayfire config inspection and narrow safe writes for the Wayfire Settings Hub module.
//!
//! This service intentionally parses only known safe facts and mutates only
//! explicit AIOS-owned settings. It does not expose a raw editor or attempt
//! compositor reloads.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt, fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WayfireConfigStatus {
    Loaded,
    Missing,
    Unreadable(String),
}

impl WayfireConfigStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Loaded => "Loaded".to_string(),
            Self::Missing => "Missing".to_string(),
            Self::Unreadable(reason) => format!("Unreadable: {reason}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotValue {
    On,
    Off,
    Unknown,
}

impl SnapshotValue {
    pub fn label(&self) -> &'static str {
        match self {
            Self::On => "On",
            Self::Off => "Off",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceSpeedPreset {
    Fast,
    Balanced,
    Smooth,
}

impl WorkspaceSpeedPreset {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Fast => "Fast",
            Self::Balanced => "Balanced",
            Self::Smooth => "Smooth",
        }
    }

    pub fn duration_ms(&self) -> u32 {
        match self {
            Self::Fast => 150,
            Self::Balanced => 300,
            Self::Smooth => 500,
        }
    }

    pub fn from_duration(duration_ms: u32) -> Option<Self> {
        match duration_ms {
            150 => Some(Self::Fast),
            300 => Some(Self::Balanced),
            500 => Some(Self::Smooth),
            _ => None,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Fast => Self::Balanced,
            Self::Balanced => Self::Smooth,
            Self::Smooth => Self::Fast,
        }
    }

    pub fn previous(self) -> Self {
        match self {
            Self::Fast => Self::Smooth,
            Self::Balanced => Self::Fast,
            Self::Smooth => Self::Balanced,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceSwitchSpeed {
    Preset(WorkspaceSpeedPreset),
    Custom(u32),
    Unknown,
}

impl WorkspaceSwitchSpeed {
    pub fn label(&self) -> String {
        match self {
            Self::Preset(preset) => preset.label().to_string(),
            Self::Custom(_) => "Custom".to_string(),
            Self::Unknown => "Unknown".to_string(),
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Self::Preset(preset) => format!("{} ms", preset.duration_ms()),
            Self::Custom(duration_ms) => format!("{duration_ms} ms"),
            Self::Unknown => "Unknown".to_string(),
        }
    }

    pub fn duration_ms(&self) -> Option<u32> {
        match self {
            Self::Preset(preset) => Some(preset.duration_ms()),
            Self::Custom(duration_ms) => Some(*duration_ms),
            Self::Unknown => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutostartEntry {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WayfireConfigSnapshot {
    pub config_path: PathBuf,
    pub status: WayfireConfigStatus,
    pub command_section_present: bool,
    pub enabled_plugins: Vec<String>,
    pub autostart_entries: Vec<AutostartEntry>,
    pub window_animations: SnapshotValue,
    pub wobbly_windows: SnapshotValue,
    pub cube_workspaces: SnapshotValue,
    pub focus_follows_pointer: SnapshotValue,
    pub workspace_switch_duration: Option<String>,
    pub workspace_switch_speed: WorkspaceSwitchSpeed,
    pub workspace_wraparound: SnapshotValue,
    pub workspace_plugins: Vec<String>,
    pub blur_plugin_present: SnapshotValue,
    pub waybar_autostart: SnapshotValue,
    pub background_autostart: SnapshotValue,
    pub notification_autostart: SnapshotValue,
    pub reload_support: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnimationApplyStatus {
    Ready,
    AlreadyConfigured,
    PluginMissing,
    UnsupportedConfigState(String),
    ConfigMissing,
}

impl AnimationApplyStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Ready => "Ready".to_string(),
            Self::AlreadyConfigured => "Already configured".to_string(),
            Self::PluginMissing => "Window animations plugin is not enabled.".to_string(),
            Self::UnsupportedConfigState(reason) => format!("Unsupported config state: {reason}"),
            Self::ConfigMissing => "Config missing".to_string(),
        }
    }

    pub fn can_apply(&self) -> bool {
        matches!(self, Self::Ready | Self::PluginMissing)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimationPreview {
    pub current: SnapshotValue,
    pub target_enabled: bool,
    pub status: AnimationApplyStatus,
    pub will_add_plugin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimationApplyResult {
    pub config_path: PathBuf,
    pub backup_path: PathBuf,
    pub enabled: bool,
    pub plugin_added: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WobblyApplyStatus {
    Ready,
    AlreadyConfigured,
    UnsupportedConfigState(String),
    ConfigMissing,
}

impl WobblyApplyStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Ready => "Ready".to_string(),
            Self::AlreadyConfigured => "Already configured".to_string(),
            Self::UnsupportedConfigState(reason) => format!("Unsupported config state: {reason}"),
            Self::ConfigMissing => "Config missing".to_string(),
        }
    }

    pub fn can_apply(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WobblyPreview {
    pub current: SnapshotValue,
    pub target_enabled: bool,
    pub status: WobblyApplyStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WobblyApplyResult {
    pub config_path: PathBuf,
    pub backup_path: PathBuf,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CubeApplyStatus {
    Ready,
    AlreadyConfigured,
    UnsupportedConfigState(String),
    ConfigMissing,
}

impl CubeApplyStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Ready => "Ready".to_string(),
            Self::AlreadyConfigured => "Already configured".to_string(),
            Self::UnsupportedConfigState(reason) => format!("Unsupported config state: {reason}"),
            Self::ConfigMissing => "Config missing".to_string(),
        }
    }

    pub fn can_apply(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CubePreview {
    pub current: SnapshotValue,
    pub target_enabled: bool,
    pub status: CubeApplyStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CubeApplyResult {
    pub config_path: PathBuf,
    pub backup_path: PathBuf,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceSpeedApplyStatus {
    Ready,
    AlreadyConfigured,
    UnsupportedConfigState(String),
    ConfigMissing,
}

impl WorkspaceSpeedApplyStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Ready => "Ready".to_string(),
            Self::AlreadyConfigured => "Already configured".to_string(),
            Self::UnsupportedConfigState(reason) => format!("Unsupported config state: {reason}"),
            Self::ConfigMissing => "Config missing".to_string(),
        }
    }

    pub fn can_apply(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceSpeedPreview {
    pub current: WorkspaceSwitchSpeed,
    pub target_preset: WorkspaceSpeedPreset,
    pub status: WorkspaceSpeedApplyStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceSpeedApplyResult {
    pub config_path: PathBuf,
    pub backup_path: PathBuf,
    pub preset: WorkspaceSpeedPreset,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceWraparoundApplyStatus {
    Ready,
    AlreadyConfigured,
    UnsupportedConfigState(String),
    ConfigMissing,
}

impl WorkspaceWraparoundApplyStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Ready => "Ready".to_string(),
            Self::AlreadyConfigured => "Already configured".to_string(),
            Self::UnsupportedConfigState(reason) => format!("Unsupported config state: {reason}"),
            Self::ConfigMissing => "Config missing".to_string(),
        }
    }

    pub fn can_apply(&self) -> bool {
        matches!(self, Self::Ready)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceWraparoundPreview {
    pub current: SnapshotValue,
    pub target_enabled: bool,
    pub status: WorkspaceWraparoundApplyStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceWraparoundApplyResult {
    pub config_path: PathBuf,
    pub backup_path: PathBuf,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnimationApplyError {
    Blocked(AnimationApplyStatus),
    ReadFailed { path: PathBuf, reason: String },
    BackupFailed { path: PathBuf, reason: String },
    WriteFailed { path: PathBuf, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WobblyApplyError {
    Blocked(WobblyApplyStatus),
    ReadFailed { path: PathBuf, reason: String },
    BackupFailed { path: PathBuf, reason: String },
    WriteFailed { path: PathBuf, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CubeApplyError {
    Blocked(CubeApplyStatus),
    ReadFailed { path: PathBuf, reason: String },
    BackupFailed { path: PathBuf, reason: String },
    WriteFailed { path: PathBuf, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceSpeedApplyError {
    Blocked(WorkspaceSpeedApplyStatus),
    ReadFailed { path: PathBuf, reason: String },
    BackupFailed { path: PathBuf, reason: String },
    WriteFailed { path: PathBuf, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceWraparoundApplyError {
    Blocked(WorkspaceWraparoundApplyStatus),
    ReadFailed { path: PathBuf, reason: String },
    BackupFailed { path: PathBuf, reason: String },
    WriteFailed { path: PathBuf, reason: String },
}

impl fmt::Display for AnimationApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blocked(status) => write!(
                f,
                "Window animations cannot be applied: {}.",
                status.label()
            ),
            Self::ReadFailed { path, reason } => {
                write!(f, "Could not read {}: {reason}", path.display())
            }
            Self::BackupFailed { path, reason } => {
                write!(f, "Could not create backup {}: {reason}", path.display())
            }
            Self::WriteFailed { path, reason } => {
                write!(f, "Could not write {}: {reason}", path.display())
            }
        }
    }
}

impl fmt::Display for WobblyApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blocked(status) => {
                write!(f, "Wobbly windows cannot be applied: {}.", status.label())
            }
            Self::ReadFailed { path, reason } => {
                write!(f, "Could not read {}: {reason}", path.display())
            }
            Self::BackupFailed { path, reason } => {
                write!(f, "Could not create backup {}: {reason}", path.display())
            }
            Self::WriteFailed { path, reason } => {
                write!(f, "Could not write {}: {reason}", path.display())
            }
        }
    }
}

impl fmt::Display for CubeApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blocked(status) => {
                write!(
                    f,
                    "Cube workspace effect cannot be applied: {}.",
                    status.label()
                )
            }
            Self::ReadFailed { path, reason } => {
                write!(f, "Could not read {}: {reason}", path.display())
            }
            Self::BackupFailed { path, reason } => {
                write!(f, "Could not create backup {}: {reason}", path.display())
            }
            Self::WriteFailed { path, reason } => {
                write!(f, "Could not write {}: {reason}", path.display())
            }
        }
    }
}

impl fmt::Display for WorkspaceSpeedApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blocked(status) => write!(
                f,
                "Workspace switch speed cannot be applied: {}.",
                status.label()
            ),
            Self::ReadFailed { path, reason } => {
                write!(f, "Could not read {}: {reason}", path.display())
            }
            Self::BackupFailed { path, reason } => {
                write!(f, "Could not create backup {}: {reason}", path.display())
            }
            Self::WriteFailed { path, reason } => {
                write!(f, "Could not write {}: {reason}", path.display())
            }
        }
    }
}

impl fmt::Display for WorkspaceWraparoundApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blocked(status) => write!(
                f,
                "Workspace wraparound cannot be applied: {}.",
                status.label()
            ),
            Self::ReadFailed { path, reason } => {
                write!(f, "Could not read {}: {reason}", path.display())
            }
            Self::BackupFailed { path, reason } => {
                write!(f, "Could not create backup {}: {reason}", path.display())
            }
            Self::WriteFailed { path, reason } => {
                write!(f, "Could not write {}: {reason}", path.display())
            }
        }
    }
}

impl WayfireConfigSnapshot {
    fn missing(path: PathBuf) -> Self {
        Self {
            config_path: path,
            status: WayfireConfigStatus::Missing,
            command_section_present: false,
            enabled_plugins: Vec::new(),
            autostart_entries: Vec::new(),
            window_animations: SnapshotValue::Unknown,
            wobbly_windows: SnapshotValue::Unknown,
            cube_workspaces: SnapshotValue::Unknown,
            focus_follows_pointer: SnapshotValue::Unknown,
            workspace_switch_duration: None,
            workspace_switch_speed: WorkspaceSwitchSpeed::Unknown,
            workspace_wraparound: SnapshotValue::Unknown,
            workspace_plugins: Vec::new(),
            blur_plugin_present: SnapshotValue::Unknown,
            waybar_autostart: SnapshotValue::Unknown,
            background_autostart: SnapshotValue::Unknown,
            notification_autostart: SnapshotValue::Unknown,
            reload_support: "Unknown / not available".to_string(),
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct WayfireConfigService;

impl WayfireConfigService {
    pub fn config_path(&self) -> PathBuf {
        default_wayfire_config_path()
    }

    pub fn snapshot(&self) -> WayfireConfigSnapshot {
        let path = self.config_path();
        Self::snapshot_path(&path)
    }

    pub fn snapshot_path(path: &Path) -> WayfireConfigSnapshot {
        if !path.exists() {
            return WayfireConfigSnapshot::missing(path.to_path_buf());
        }

        match fs::read_to_string(path) {
            Ok(body) => parse_wayfire_config(path.to_path_buf(), &body),
            Err(err) => unreadable_snapshot(path.to_path_buf(), err),
        }
    }

    pub fn preview_window_animations(&self, target_enabled: bool) -> AnimationPreview {
        Self::preview_window_animations_path(&self.config_path(), target_enabled)
    }

    pub fn preview_window_animations_path(path: &Path, target_enabled: bool) -> AnimationPreview {
        if !path.exists() {
            return AnimationPreview {
                current: SnapshotValue::Unknown,
                target_enabled,
                status: AnimationApplyStatus::ConfigMissing,
                will_add_plugin: false,
            };
        }

        let body = match fs::read_to_string(path) {
            Ok(body) => body,
            Err(err) => {
                return AnimationPreview {
                    current: SnapshotValue::Unknown,
                    target_enabled,
                    status: AnimationApplyStatus::UnsupportedConfigState(err.to_string()),
                    will_add_plugin: false,
                };
            }
        };
        preview_window_animations_text(&body, target_enabled)
    }

    pub fn apply_window_animations(
        &self,
        target_enabled: bool,
    ) -> Result<AnimationApplyResult, AnimationApplyError> {
        Self::apply_window_animations_path(
            &self.config_path(),
            target_enabled,
            &chrono::Local::now().format("%Y%m%d-%H%M%S").to_string(),
        )
    }

    pub fn apply_window_animations_path(
        path: &Path,
        target_enabled: bool,
        timestamp: &str,
    ) -> Result<AnimationApplyResult, AnimationApplyError> {
        if !path.exists() {
            return Err(AnimationApplyError::Blocked(
                AnimationApplyStatus::ConfigMissing,
            ));
        }
        let body = fs::read_to_string(path).map_err(|err| AnimationApplyError::ReadFailed {
            path: path.to_path_buf(),
            reason: err.to_string(),
        })?;
        let preview = preview_window_animations_text(&body, target_enabled);
        if !preview.status.can_apply() {
            return Err(AnimationApplyError::Blocked(preview.status));
        }

        let backup_path = backup_path_for(path, timestamp);
        fs::copy(path, &backup_path).map_err(|err| AnimationApplyError::BackupFailed {
            path: backup_path.clone(),
            reason: err.to_string(),
        })?;

        let updated_body = update_window_animations_text(&body, target_enabled)
            .map_err(AnimationApplyError::Blocked)?;
        write_config_atomically(path, &updated_body).map_err(|err| {
            AnimationApplyError::WriteFailed {
                path: path.to_path_buf(),
                reason: err.to_string(),
            }
        })?;

        Ok(AnimationApplyResult {
            config_path: path.to_path_buf(),
            backup_path,
            enabled: target_enabled,
            plugin_added: preview.will_add_plugin,
        })
    }

    pub fn preview_wobbly_windows(&self, target_enabled: bool) -> WobblyPreview {
        Self::preview_wobbly_windows_path(&self.config_path(), target_enabled)
    }

    pub fn preview_wobbly_windows_path(path: &Path, target_enabled: bool) -> WobblyPreview {
        if !path.exists() {
            return WobblyPreview {
                current: SnapshotValue::Unknown,
                target_enabled,
                status: WobblyApplyStatus::ConfigMissing,
            };
        }

        let body = match fs::read_to_string(path) {
            Ok(body) => body,
            Err(err) => {
                return WobblyPreview {
                    current: SnapshotValue::Unknown,
                    target_enabled,
                    status: WobblyApplyStatus::UnsupportedConfigState(err.to_string()),
                };
            }
        };
        preview_wobbly_windows_text(&body, target_enabled)
    }

    pub fn apply_wobbly_windows(
        &self,
        target_enabled: bool,
    ) -> Result<WobblyApplyResult, WobblyApplyError> {
        Self::apply_wobbly_windows_path(
            &self.config_path(),
            target_enabled,
            &chrono::Local::now().format("%Y%m%d-%H%M%S").to_string(),
        )
    }

    pub fn apply_wobbly_windows_path(
        path: &Path,
        target_enabled: bool,
        timestamp: &str,
    ) -> Result<WobblyApplyResult, WobblyApplyError> {
        if !path.exists() {
            return Err(WobblyApplyError::Blocked(WobblyApplyStatus::ConfigMissing));
        }
        let body = fs::read_to_string(path).map_err(|err| WobblyApplyError::ReadFailed {
            path: path.to_path_buf(),
            reason: err.to_string(),
        })?;
        let preview = preview_wobbly_windows_text(&body, target_enabled);
        if !preview.status.can_apply() {
            return Err(WobblyApplyError::Blocked(preview.status));
        }

        let backup_path = backup_path_for(path, timestamp);
        fs::copy(path, &backup_path).map_err(|err| WobblyApplyError::BackupFailed {
            path: backup_path.clone(),
            reason: err.to_string(),
        })?;

        let updated_body =
            update_wobbly_windows_text(&body, target_enabled).map_err(WobblyApplyError::Blocked)?;
        write_config_atomically(path, &updated_body).map_err(|err| {
            WobblyApplyError::WriteFailed {
                path: path.to_path_buf(),
                reason: err.to_string(),
            }
        })?;

        Ok(WobblyApplyResult {
            config_path: path.to_path_buf(),
            backup_path,
            enabled: target_enabled,
        })
    }

    pub fn preview_cube_workspaces(&self, target_enabled: bool) -> CubePreview {
        Self::preview_cube_workspaces_path(&self.config_path(), target_enabled)
    }

    pub fn preview_cube_workspaces_path(path: &Path, target_enabled: bool) -> CubePreview {
        if !path.exists() {
            return CubePreview {
                current: SnapshotValue::Unknown,
                target_enabled,
                status: CubeApplyStatus::ConfigMissing,
            };
        }

        let body = match fs::read_to_string(path) {
            Ok(body) => body,
            Err(err) => {
                return CubePreview {
                    current: SnapshotValue::Unknown,
                    target_enabled,
                    status: CubeApplyStatus::UnsupportedConfigState(err.to_string()),
                };
            }
        };
        preview_cube_workspaces_text(&body, target_enabled)
    }

    pub fn apply_cube_workspaces(
        &self,
        target_enabled: bool,
    ) -> Result<CubeApplyResult, CubeApplyError> {
        Self::apply_cube_workspaces_path(
            &self.config_path(),
            target_enabled,
            &chrono::Local::now().format("%Y%m%d-%H%M%S").to_string(),
        )
    }

    pub fn apply_cube_workspaces_path(
        path: &Path,
        target_enabled: bool,
        timestamp: &str,
    ) -> Result<CubeApplyResult, CubeApplyError> {
        if !path.exists() {
            return Err(CubeApplyError::Blocked(CubeApplyStatus::ConfigMissing));
        }
        let body = fs::read_to_string(path).map_err(|err| CubeApplyError::ReadFailed {
            path: path.to_path_buf(),
            reason: err.to_string(),
        })?;
        let preview = preview_cube_workspaces_text(&body, target_enabled);
        if !preview.status.can_apply() {
            return Err(CubeApplyError::Blocked(preview.status));
        }

        let backup_path = backup_path_for(path, timestamp);
        fs::copy(path, &backup_path).map_err(|err| CubeApplyError::BackupFailed {
            path: backup_path.clone(),
            reason: err.to_string(),
        })?;

        let updated_body =
            update_cube_workspaces_text(&body, target_enabled).map_err(CubeApplyError::Blocked)?;
        write_config_atomically(path, &updated_body).map_err(|err| {
            CubeApplyError::WriteFailed {
                path: path.to_path_buf(),
                reason: err.to_string(),
            }
        })?;

        Ok(CubeApplyResult {
            config_path: path.to_path_buf(),
            backup_path,
            enabled: target_enabled,
        })
    }

    pub fn preview_workspace_switch_speed(
        &self,
        target_preset: WorkspaceSpeedPreset,
    ) -> WorkspaceSpeedPreview {
        Self::preview_workspace_switch_speed_path(&self.config_path(), target_preset)
    }

    pub fn preview_workspace_switch_speed_path(
        path: &Path,
        target_preset: WorkspaceSpeedPreset,
    ) -> WorkspaceSpeedPreview {
        if !path.exists() {
            return WorkspaceSpeedPreview {
                current: WorkspaceSwitchSpeed::Unknown,
                target_preset,
                status: WorkspaceSpeedApplyStatus::ConfigMissing,
            };
        }

        let body = match fs::read_to_string(path) {
            Ok(body) => body,
            Err(err) => {
                return WorkspaceSpeedPreview {
                    current: WorkspaceSwitchSpeed::Unknown,
                    target_preset,
                    status: WorkspaceSpeedApplyStatus::UnsupportedConfigState(err.to_string()),
                };
            }
        };
        preview_workspace_switch_speed_text(&body, target_preset)
    }

    pub fn apply_workspace_switch_speed(
        &self,
        target_preset: WorkspaceSpeedPreset,
    ) -> Result<WorkspaceSpeedApplyResult, WorkspaceSpeedApplyError> {
        Self::apply_workspace_switch_speed_path(
            &self.config_path(),
            target_preset,
            &chrono::Local::now().format("%Y%m%d-%H%M%S").to_string(),
        )
    }

    pub fn apply_workspace_switch_speed_path(
        path: &Path,
        target_preset: WorkspaceSpeedPreset,
        timestamp: &str,
    ) -> Result<WorkspaceSpeedApplyResult, WorkspaceSpeedApplyError> {
        if !path.exists() {
            return Err(WorkspaceSpeedApplyError::Blocked(
                WorkspaceSpeedApplyStatus::ConfigMissing,
            ));
        }
        let body =
            fs::read_to_string(path).map_err(|err| WorkspaceSpeedApplyError::ReadFailed {
                path: path.to_path_buf(),
                reason: err.to_string(),
            })?;
        let preview = preview_workspace_switch_speed_text(&body, target_preset);
        if !preview.status.can_apply() {
            return Err(WorkspaceSpeedApplyError::Blocked(preview.status));
        }

        let backup_path = backup_path_for(path, timestamp);
        fs::copy(path, &backup_path).map_err(|err| WorkspaceSpeedApplyError::BackupFailed {
            path: backup_path.clone(),
            reason: err.to_string(),
        })?;

        let updated_body = update_workspace_switch_speed_text(&body, target_preset)
            .map_err(WorkspaceSpeedApplyError::Blocked)?;
        write_config_atomically(path, &updated_body).map_err(|err| {
            WorkspaceSpeedApplyError::WriteFailed {
                path: path.to_path_buf(),
                reason: err.to_string(),
            }
        })?;

        Ok(WorkspaceSpeedApplyResult {
            config_path: path.to_path_buf(),
            backup_path,
            preset: target_preset,
        })
    }

    pub fn preview_workspace_wraparound(&self, target_enabled: bool) -> WorkspaceWraparoundPreview {
        Self::preview_workspace_wraparound_path(&self.config_path(), target_enabled)
    }

    pub fn preview_workspace_wraparound_path(
        path: &Path,
        target_enabled: bool,
    ) -> WorkspaceWraparoundPreview {
        if !path.exists() {
            return WorkspaceWraparoundPreview {
                current: SnapshotValue::Unknown,
                target_enabled,
                status: WorkspaceWraparoundApplyStatus::ConfigMissing,
            };
        }

        let body = match fs::read_to_string(path) {
            Ok(body) => body,
            Err(err) => {
                return WorkspaceWraparoundPreview {
                    current: SnapshotValue::Unknown,
                    target_enabled,
                    status: WorkspaceWraparoundApplyStatus::UnsupportedConfigState(err.to_string()),
                };
            }
        };
        preview_workspace_wraparound_text(&body, target_enabled)
    }

    pub fn apply_workspace_wraparound(
        &self,
        target_enabled: bool,
    ) -> Result<WorkspaceWraparoundApplyResult, WorkspaceWraparoundApplyError> {
        Self::apply_workspace_wraparound_path(
            &self.config_path(),
            target_enabled,
            &chrono::Local::now().format("%Y%m%d-%H%M%S").to_string(),
        )
    }

    pub fn apply_workspace_wraparound_path(
        path: &Path,
        target_enabled: bool,
        timestamp: &str,
    ) -> Result<WorkspaceWraparoundApplyResult, WorkspaceWraparoundApplyError> {
        if !path.exists() {
            return Err(WorkspaceWraparoundApplyError::Blocked(
                WorkspaceWraparoundApplyStatus::ConfigMissing,
            ));
        }
        let body =
            fs::read_to_string(path).map_err(|err| WorkspaceWraparoundApplyError::ReadFailed {
                path: path.to_path_buf(),
                reason: err.to_string(),
            })?;
        let preview = preview_workspace_wraparound_text(&body, target_enabled);
        if !preview.status.can_apply() {
            return Err(WorkspaceWraparoundApplyError::Blocked(preview.status));
        }

        let backup_path = backup_path_for(path, timestamp);
        fs::copy(path, &backup_path).map_err(|err| {
            WorkspaceWraparoundApplyError::BackupFailed {
                path: backup_path.clone(),
                reason: err.to_string(),
            }
        })?;

        let updated_body = update_workspace_wraparound_text(&body, target_enabled)
            .map_err(WorkspaceWraparoundApplyError::Blocked)?;
        write_config_atomically(path, &updated_body).map_err(|err| {
            WorkspaceWraparoundApplyError::WriteFailed {
                path: path.to_path_buf(),
                reason: err.to_string(),
            }
        })?;

        Ok(WorkspaceWraparoundApplyResult {
            config_path: path.to_path_buf(),
            backup_path,
            enabled: target_enabled,
        })
    }
}

fn unreadable_snapshot(path: PathBuf, err: io::Error) -> WayfireConfigSnapshot {
    let mut snapshot = WayfireConfigSnapshot::missing(path);
    snapshot.status = WayfireConfigStatus::Unreadable(err.to_string());
    snapshot
}

#[derive(Debug, Clone)]
struct AnimationConfigShape {
    animate_section: bool,
    animate_enabled_line: usize,
    animate_enabled: SnapshotValue,
    plugins_line: Option<usize>,
    plugins: Vec<String>,
}

#[derive(Debug, Clone)]
struct CorePluginsShape {
    plugins_line: usize,
    plugins: Vec<String>,
}

#[derive(Debug, Clone)]
struct VswitchDurationShape {
    duration_line: usize,
    duration_ms: u32,
}

#[derive(Debug, Clone)]
struct VswitchWraparoundShape {
    wraparound_line: usize,
    wraparound: SnapshotValue,
}

fn preview_window_animations_text(body: &str, target_enabled: bool) -> AnimationPreview {
    match inspect_animation_config(body) {
        Err(reason) => AnimationPreview {
            current: SnapshotValue::Unknown,
            target_enabled,
            status: AnimationApplyStatus::UnsupportedConfigState(reason),
            will_add_plugin: false,
        },
        Ok(shape) => {
            if !shape.animate_section {
                return AnimationPreview {
                    current: SnapshotValue::Unknown,
                    target_enabled,
                    status: AnimationApplyStatus::UnsupportedConfigState(
                        "[animate] section is missing.".to_string(),
                    ),
                    will_add_plugin: false,
                };
            }

            let plugin_missing = !shape.plugins.iter().any(|plugin| plugin == "animate");
            let status =
                if shape.animate_enabled == bool_snapshot(target_enabled) && !plugin_missing {
                    AnimationApplyStatus::AlreadyConfigured
                } else if plugin_missing {
                    AnimationApplyStatus::PluginMissing
                } else {
                    AnimationApplyStatus::Ready
                };

            AnimationPreview {
                current: shape.animate_enabled,
                target_enabled,
                status,
                will_add_plugin: plugin_missing,
            }
        }
    }
}

fn update_window_animations_text(
    body: &str,
    target_enabled: bool,
) -> Result<String, AnimationApplyStatus> {
    let shape =
        inspect_animation_config(body).map_err(AnimationApplyStatus::UnsupportedConfigState)?;
    if !shape.animate_section {
        return Err(AnimationApplyStatus::UnsupportedConfigState(
            "[animate] section is missing.".to_string(),
        ));
    }

    let mut lines: Vec<String> = body.lines().map(str::to_string).collect();
    let enabled_value = if target_enabled { "true" } else { "false" };
    lines[shape.animate_enabled_line] = format!("enabled = {enabled_value}");

    if !shape.plugins.iter().any(|plugin| plugin == "animate") {
        let Some(plugins_line) = shape.plugins_line else {
            return Err(AnimationApplyStatus::UnsupportedConfigState(
                "[core] plugins line is missing.".to_string(),
            ));
        };
        let mut plugins = shape.plugins;
        insert_plugin_token(&mut plugins, "animate");
        lines[plugins_line] = format!("plugins = {}", plugins.join(" "));
    }

    let mut updated = lines.join("\n");
    if body.ends_with('\n') {
        updated.push('\n');
    }
    Ok(updated)
}

fn preview_wobbly_windows_text(body: &str, target_enabled: bool) -> WobblyPreview {
    match inspect_core_plugins(body) {
        Err(reason) => WobblyPreview {
            current: SnapshotValue::Unknown,
            target_enabled,
            status: WobblyApplyStatus::UnsupportedConfigState(reason),
        },
        Ok(shape) => {
            let current_enabled = shape.plugins.iter().any(|plugin| plugin == "wobbly");
            let current = bool_snapshot(current_enabled);
            let status = if current_enabled == target_enabled {
                WobblyApplyStatus::AlreadyConfigured
            } else {
                WobblyApplyStatus::Ready
            };
            WobblyPreview {
                current,
                target_enabled,
                status,
            }
        }
    }
}

fn update_wobbly_windows_text(
    body: &str,
    target_enabled: bool,
) -> Result<String, WobblyApplyStatus> {
    let shape = inspect_core_plugins(body).map_err(WobblyApplyStatus::UnsupportedConfigState)?;
    let currently_enabled = shape.plugins.iter().any(|plugin| plugin == "wobbly");
    if currently_enabled == target_enabled {
        return Err(WobblyApplyStatus::AlreadyConfigured);
    }

    let mut plugins = shape.plugins;
    if target_enabled {
        insert_plugin_token(&mut plugins, "wobbly");
    } else {
        plugins.retain(|plugin| plugin != "wobbly");
    }

    let mut lines: Vec<String> = body.lines().map(str::to_string).collect();
    lines[shape.plugins_line] = format!("plugins = {}", plugins.join(" "));

    let mut updated = lines.join("\n");
    if body.ends_with('\n') {
        updated.push('\n');
    }
    Ok(updated)
}

fn preview_cube_workspaces_text(body: &str, target_enabled: bool) -> CubePreview {
    match inspect_core_plugins(body) {
        Err(reason) => CubePreview {
            current: SnapshotValue::Unknown,
            target_enabled,
            status: CubeApplyStatus::UnsupportedConfigState(reason),
        },
        Ok(shape) => {
            let current_enabled = shape.plugins.iter().any(|plugin| plugin == "cube");
            let current = bool_snapshot(current_enabled);
            let status = if current_enabled == target_enabled {
                CubeApplyStatus::AlreadyConfigured
            } else {
                CubeApplyStatus::Ready
            };
            CubePreview {
                current,
                target_enabled,
                status,
            }
        }
    }
}

fn update_cube_workspaces_text(
    body: &str,
    target_enabled: bool,
) -> Result<String, CubeApplyStatus> {
    let shape = inspect_core_plugins(body).map_err(CubeApplyStatus::UnsupportedConfigState)?;
    let currently_enabled = shape.plugins.iter().any(|plugin| plugin == "cube");
    if currently_enabled == target_enabled {
        return Err(CubeApplyStatus::AlreadyConfigured);
    }

    let mut plugins = shape.plugins;
    if target_enabled {
        insert_plugin_token(&mut plugins, "cube");
    } else {
        plugins.retain(|plugin| plugin != "cube");
    }

    let mut lines: Vec<String> = body.lines().map(str::to_string).collect();
    lines[shape.plugins_line] = format!("plugins = {}", plugins.join(" "));

    let mut updated = lines.join("\n");
    if body.ends_with('\n') {
        updated.push('\n');
    }
    Ok(updated)
}

const AIOS_PREFERRED_PLUGIN_ORDER: &[&str] = &[
    "autostart",
    "blur",
    "move",
    "resize",
    "vswitch",
    "oswitch",
    "vswipe",
    "expo",
    "grid",
    "animate",
    "idle",
    "switcher",
    "fast-switcher",
    "command",
    "decoration",
    "session-lock",
    "window-rules",
    "extra-gestures",
    "wm-actions",
    "cube",
    "follow-focus",
    "foreign-toplevel",
    "wobbly",
];

fn insert_plugin_token(plugins: &mut Vec<String>, token: &str) {
    if plugins.iter().any(|plugin| plugin == token) {
        return;
    }

    let Some(token_rank) = preferred_plugin_rank(token) else {
        plugins.push(token.to_string());
        return;
    };

    let insert_at = plugins
        .iter()
        .position(|plugin| preferred_plugin_rank(plugin).is_some_and(|rank| rank > token_rank))
        .unwrap_or(plugins.len());
    plugins.insert(insert_at, token.to_string());
}

fn preferred_plugin_rank(token: &str) -> Option<usize> {
    AIOS_PREFERRED_PLUGIN_ORDER
        .iter()
        .position(|known| *known == token)
}

fn inspect_core_plugins(body: &str) -> Result<CorePluginsShape, String> {
    let mut current_section: Option<String> = None;
    let mut plugins_line = None;
    let mut plugins = Vec::new();

    for (index, line) in body.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let section = trimmed
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim()
                .to_string();
            current_section = Some(section);
            continue;
        }

        if current_section.as_deref() == Some("core") && trimmed.starts_with("plugins") {
            let Some((key, value)) = trimmed.split_once('=') else {
                return Err("[core] plugins line is malformed.".to_string());
            };
            if key.trim() != "plugins" {
                continue;
            }
            if plugins_line.is_some() {
                return Err("[core] has multiple plugins lines.".to_string());
            }
            plugins_line = Some(index);
            plugins = value.split_whitespace().map(str::to_string).collect();
        }
    }

    let Some(plugins_line) = plugins_line else {
        return Err("[core] plugins line is missing.".to_string());
    };
    let mut seen = BTreeSet::new();
    for plugin in &plugins {
        if !seen.insert(plugin.as_str()) {
            return Err("[core] plugins contains duplicate entries.".to_string());
        }
    }

    Ok(CorePluginsShape {
        plugins_line,
        plugins,
    })
}

fn preview_workspace_switch_speed_text(
    body: &str,
    target_preset: WorkspaceSpeedPreset,
) -> WorkspaceSpeedPreview {
    match inspect_vswitch_duration(body) {
        Err(reason) => WorkspaceSpeedPreview {
            current: WorkspaceSwitchSpeed::Unknown,
            target_preset,
            status: WorkspaceSpeedApplyStatus::UnsupportedConfigState(reason),
        },
        Ok(shape) => {
            let current = workspace_speed_from_duration(shape.duration_ms);
            let status = if shape.duration_ms == target_preset.duration_ms() {
                WorkspaceSpeedApplyStatus::AlreadyConfigured
            } else {
                WorkspaceSpeedApplyStatus::Ready
            };
            WorkspaceSpeedPreview {
                current,
                target_preset,
                status,
            }
        }
    }
}

fn update_workspace_switch_speed_text(
    body: &str,
    target_preset: WorkspaceSpeedPreset,
) -> Result<String, WorkspaceSpeedApplyStatus> {
    let shape = inspect_vswitch_duration(body)
        .map_err(WorkspaceSpeedApplyStatus::UnsupportedConfigState)?;
    if shape.duration_ms == target_preset.duration_ms() {
        return Err(WorkspaceSpeedApplyStatus::AlreadyConfigured);
    }

    let mut lines: Vec<String> = body.lines().map(str::to_string).collect();
    lines[shape.duration_line] = format!("duration = {}", target_preset.duration_ms());

    let mut updated = lines.join("\n");
    if body.ends_with('\n') {
        updated.push('\n');
    }
    Ok(updated)
}

fn preview_workspace_wraparound_text(
    body: &str,
    target_enabled: bool,
) -> WorkspaceWraparoundPreview {
    match inspect_vswitch_wraparound(body) {
        Err(reason) => WorkspaceWraparoundPreview {
            current: SnapshotValue::Unknown,
            target_enabled,
            status: WorkspaceWraparoundApplyStatus::UnsupportedConfigState(reason),
        },
        Ok(shape) => {
            let target = bool_snapshot(target_enabled);
            let status = if shape.wraparound == target {
                WorkspaceWraparoundApplyStatus::AlreadyConfigured
            } else {
                WorkspaceWraparoundApplyStatus::Ready
            };
            WorkspaceWraparoundPreview {
                current: shape.wraparound,
                target_enabled,
                status,
            }
        }
    }
}

fn update_workspace_wraparound_text(
    body: &str,
    target_enabled: bool,
) -> Result<String, WorkspaceWraparoundApplyStatus> {
    let shape = inspect_vswitch_wraparound(body)
        .map_err(WorkspaceWraparoundApplyStatus::UnsupportedConfigState)?;
    let target = bool_snapshot(target_enabled);
    if shape.wraparound == target {
        return Err(WorkspaceWraparoundApplyStatus::AlreadyConfigured);
    }

    let mut lines: Vec<String> = body.lines().map(str::to_string).collect();
    let wraparound_value = if target_enabled { "true" } else { "false" };
    lines[shape.wraparound_line] = format!("wraparound = {wraparound_value}");

    let mut updated = lines.join("\n");
    if body.ends_with('\n') {
        updated.push('\n');
    }
    Ok(updated)
}

fn inspect_vswitch_duration(body: &str) -> Result<VswitchDurationShape, String> {
    let mut current_section: Option<String> = None;
    let mut vswitch_section = false;
    let mut duration_line = None;
    let mut duration_ms = None;

    for (index, line) in body.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let section = trimmed
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim()
                .to_string();
            vswitch_section |= section == "vswitch";
            current_section = Some(section);
            continue;
        }

        if current_section.as_deref() == Some("vswitch") && trimmed.starts_with("duration") {
            let Some((key, value)) = trimmed.split_once('=') else {
                return Err("[vswitch] duration line is malformed.".to_string());
            };
            if key.trim() != "duration" {
                continue;
            }
            if duration_line.is_some() {
                return Err("[vswitch] has multiple duration lines.".to_string());
            }
            let parsed = value
                .trim()
                .parse::<u32>()
                .map_err(|_| "[vswitch] duration is not a valid number.".to_string())?;
            duration_line = Some(index);
            duration_ms = Some(parsed);
        }
    }

    if !vswitch_section {
        return Err("[vswitch] section is missing.".to_string());
    }

    let Some(duration_line) = duration_line else {
        return Err("[vswitch] duration line is missing.".to_string());
    };
    let Some(duration_ms) = duration_ms else {
        return Err("[vswitch] duration line is missing.".to_string());
    };

    Ok(VswitchDurationShape {
        duration_line,
        duration_ms,
    })
}

fn inspect_vswitch_wraparound(body: &str) -> Result<VswitchWraparoundShape, String> {
    let mut current_section: Option<String> = None;
    let mut vswitch_section = false;
    let mut wraparound_line = None;
    let mut wraparound = SnapshotValue::Unknown;

    for (index, line) in body.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let section = trimmed
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim()
                .to_string();
            vswitch_section |= section == "vswitch";
            current_section = Some(section);
            continue;
        }

        if current_section.as_deref() == Some("vswitch") && trimmed.starts_with("wraparound") {
            let Some((key, value)) = trimmed.split_once('=') else {
                return Err("[vswitch] wraparound line is malformed.".to_string());
            };
            if key.trim() != "wraparound" {
                continue;
            }
            if wraparound_line.is_some() {
                return Err("[vswitch] has multiple wraparound lines.".to_string());
            }
            let parsed = bool_value(value);
            if parsed == SnapshotValue::Unknown {
                return Err("[vswitch] wraparound is not a valid boolean.".to_string());
            }
            wraparound_line = Some(index);
            wraparound = parsed;
        }
    }

    if !vswitch_section {
        return Err("[vswitch] section is missing.".to_string());
    }

    let Some(wraparound_line) = wraparound_line else {
        return Err("[vswitch] wraparound line is missing.".to_string());
    };

    Ok(VswitchWraparoundShape {
        wraparound_line,
        wraparound,
    })
}

fn workspace_speed_from_duration(duration_ms: u32) -> WorkspaceSwitchSpeed {
    WorkspaceSpeedPreset::from_duration(duration_ms)
        .map(WorkspaceSwitchSpeed::Preset)
        .unwrap_or(WorkspaceSwitchSpeed::Custom(duration_ms))
}

fn inspect_animation_config(body: &str) -> Result<AnimationConfigShape, String> {
    let mut current_section: Option<String> = None;
    let mut animate_section = false;
    let mut animate_enabled_line = None;
    let mut animate_enabled = SnapshotValue::Unknown;
    let mut plugins_line = None;
    let mut plugins = Vec::new();

    for (index, line) in body.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let section = trimmed
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim()
                .to_string();
            animate_section |= section == "animate";
            current_section = Some(section);
            continue;
        }

        match current_section.as_deref() {
            Some("core") if trimmed.starts_with("plugins") => {
                let Some((key, value)) = trimmed.split_once('=') else {
                    return Err("[core] plugins line is malformed.".to_string());
                };
                if key.trim() != "plugins" {
                    continue;
                }
                if plugins_line.is_some() {
                    return Err("[core] has multiple plugins lines.".to_string());
                }
                plugins_line = Some(index);
                plugins = value.split_whitespace().map(str::to_string).collect();
            }
            Some("animate") if trimmed.starts_with("enabled") => {
                let Some((key, value)) = trimmed.split_once('=') else {
                    return Err("[animate] enabled line is malformed.".to_string());
                };
                if key.trim() != "enabled" {
                    continue;
                }
                if animate_enabled_line.is_some() {
                    return Err("[animate] has multiple enabled lines.".to_string());
                }
                animate_enabled_line = Some(index);
                animate_enabled = bool_value(value);
                if animate_enabled == SnapshotValue::Unknown {
                    return Err("[animate] enabled value is not a boolean.".to_string());
                }
            }
            _ => {}
        }
    }

    if plugins_line.is_none() {
        return Err("[core] plugins line is missing.".to_string());
    }
    if !animate_section {
        return Ok(AnimationConfigShape {
            animate_section,
            animate_enabled_line: 0,
            animate_enabled,
            plugins_line,
            plugins,
        });
    }
    let Some(animate_enabled_line) = animate_enabled_line else {
        return Err("[animate] enabled line is missing.".to_string());
    };

    Ok(AnimationConfigShape {
        animate_section,
        animate_enabled_line,
        animate_enabled,
        plugins_line,
        plugins,
    })
}

fn bool_snapshot(value: bool) -> SnapshotValue {
    if value {
        SnapshotValue::On
    } else {
        SnapshotValue::Off
    }
}

fn parse_wayfire_config(path: PathBuf, body: &str) -> WayfireConfigSnapshot {
    let sections = parse_sections(body);
    let core_plugins = inspect_core_plugins(body).ok();
    let enabled_plugins: Vec<String> = core_plugins
        .as_ref()
        .map(|shape| shape.plugins.clone())
        .or_else(|| {
            sections
                .get("core")
                .and_then(|core| core.get("plugins"))
                .map(|plugins| plugins.split_whitespace().map(str::to_string).collect())
        })
        .unwrap_or_default();
    let autostart_entries: Vec<AutostartEntry> = sections
        .get("autostart")
        .map(|entries| {
            entries
                .iter()
                .map(|(key, value)| AutostartEntry {
                    key: key.clone(),
                    value: value.clone(),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let workspace_plugin_names = ["vswitch", "expo", "cube", "grid", "switcher", "vswipe"];
    let workspace_plugins = enabled_plugins
        .iter()
        .filter(|plugin| workspace_plugin_names.contains(&plugin.as_str()))
        .cloned()
        .collect();

    WayfireConfigSnapshot {
        config_path: path,
        status: WayfireConfigStatus::Loaded,
        command_section_present: sections.contains_key("command"),
        window_animations: section_bool(&sections, "animate", "enabled"),
        wobbly_windows: match core_plugins {
            Some(_) if enabled_plugins.iter().any(|plugin| plugin == "wobbly") => SnapshotValue::On,
            Some(_) => SnapshotValue::Off,
            None => SnapshotValue::Unknown,
        },
        cube_workspaces: match core_plugins {
            Some(_) if enabled_plugins.iter().any(|plugin| plugin == "cube") => SnapshotValue::On,
            Some(_) => SnapshotValue::Off,
            None => SnapshotValue::Unknown,
        },
        focus_follows_pointer: section_bool(&sections, "follow-focus", "change_view"),
        workspace_switch_duration: sections
            .get("vswitch")
            .and_then(|vswitch| vswitch.get("duration"))
            .cloned(),
        workspace_switch_speed: inspect_vswitch_duration(body)
            .map(|shape| workspace_speed_from_duration(shape.duration_ms))
            .unwrap_or(WorkspaceSwitchSpeed::Unknown),
        workspace_wraparound: inspect_vswitch_wraparound(body)
            .map(|shape| shape.wraparound)
            .unwrap_or(SnapshotValue::Unknown),
        blur_plugin_present: if enabled_plugins.iter().any(|plugin| plugin == "blur") {
            SnapshotValue::On
        } else {
            SnapshotValue::Off
        },
        waybar_autostart: autostart_contains(&autostart_entries, "waybar"),
        background_autostart: autostart_contains(&autostart_entries, "swaybg"),
        notification_autostart: autostart_contains_any(&autostart_entries, &["mako", "swaync"]),
        enabled_plugins,
        autostart_entries,
        workspace_plugins,
        reload_support: "Unknown / not available".to_string(),
    }
}

fn parse_sections(body: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut sections: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut current_section: Option<String> = None;

    for line in body.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let section = trimmed
                .trim_start_matches('[')
                .trim_end_matches(']')
                .trim()
                .to_string();
            sections.entry(section.clone()).or_default();
            current_section = Some(section);
            continue;
        }

        let Some(section) = current_section.as_ref() else {
            continue;
        };
        let Some((key, value)) = trimmed.split_once('=') else {
            continue;
        };
        sections
            .entry(section.clone())
            .or_default()
            .insert(key.trim().to_string(), value.trim().to_string());
    }

    sections
}

fn section_bool(
    sections: &BTreeMap<String, BTreeMap<String, String>>,
    section: &str,
    key: &str,
) -> SnapshotValue {
    sections
        .get(section)
        .and_then(|entries| entries.get(key))
        .map(|value| bool_value(value))
        .unwrap_or(SnapshotValue::Unknown)
}

fn bool_value(value: &str) -> SnapshotValue {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "1" | "on" | "enabled" => SnapshotValue::On,
        "false" | "no" | "0" | "off" | "disabled" => SnapshotValue::Off,
        _ => SnapshotValue::Unknown,
    }
}

fn autostart_contains(entries: &[AutostartEntry], needle: &str) -> SnapshotValue {
    autostart_contains_any(entries, &[needle])
}

fn autostart_contains_any(entries: &[AutostartEntry], needles: &[&str]) -> SnapshotValue {
    let found = entries.iter().any(|entry| {
        let haystack = format!("{} {}", entry.key, entry.value).to_ascii_lowercase();
        needles.iter().any(|needle| haystack.contains(needle))
    });
    if found {
        SnapshotValue::On
    } else {
        SnapshotValue::Off
    }
}

fn backup_path_for(path: &Path, timestamp: &str) -> PathBuf {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("wayfire.ini");
    path.with_file_name(format!(
        "{file_name}.aios-wayfire-settings-backup-{timestamp}"
    ))
}

fn write_config_atomically(path: &Path, body: &str) -> io::Result<()> {
    let temp_path = path.with_file_name(format!(
        ".{}.aios-wayfire-settings.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("wayfire.ini")
    ));
    fs::write(&temp_path, body)?;
    fs::rename(&temp_path, path)
}

fn default_wayfire_config_path() -> PathBuf {
    let Some(home) = dirs::home_dir() else {
        return PathBuf::from(".config/wayfire.ini");
    };

    let nested = home.join(".config/wayfire/wayfire.ini");
    if nested.exists() {
        return nested;
    }

    home.join(".config/wayfire.ini")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parses_plugins_and_safe_snapshots() {
        let snapshot = parse_wayfire_config(
            PathBuf::from("/tmp/wayfire.ini"),
            r#"
[core]
plugins = autostart blur vswitch expo cube command

[animate]
enabled = false

[follow-focus]
change_view = true

[vswitch]
duration = 300
wraparound = true
"#,
        );

        assert!(snapshot.enabled_plugins.contains(&"blur".to_string()));
        assert_eq!(snapshot.wobbly_windows, SnapshotValue::Off);
        assert_eq!(snapshot.cube_workspaces, SnapshotValue::On);
        assert_eq!(snapshot.window_animations, SnapshotValue::Off);
        assert_eq!(snapshot.focus_follows_pointer, SnapshotValue::On);
        assert_eq!(snapshot.workspace_wraparound, SnapshotValue::On);
        assert_eq!(snapshot.workspace_switch_duration.as_deref(), Some("300"));
        assert!(snapshot.workspace_plugins.contains(&"vswitch".to_string()));
    }

    #[test]
    fn detects_autostart_entries() {
        let snapshot = parse_wayfire_config(
            PathBuf::from("/tmp/wayfire.ini"),
            r#"
[autostart]
bar = waybar
background = swaybg -i image.jpg -m fill
notifications = mako
"#,
        );

        assert_eq!(snapshot.autostart_entries.len(), 3);
        assert_eq!(snapshot.waybar_autostart, SnapshotValue::On);
        assert_eq!(snapshot.background_autostart, SnapshotValue::On);
        assert_eq!(snapshot.notification_autostart, SnapshotValue::On);
    }

    #[test]
    fn missing_config_is_reported_cleanly() {
        let dir = tempdir().unwrap();
        let missing = dir.path().join("missing.ini");
        let snapshot = WayfireConfigService::snapshot_path(&missing);

        assert_eq!(snapshot.status, WayfireConfigStatus::Missing);
        assert_eq!(snapshot.config_path, missing);
        assert!(snapshot.enabled_plugins.is_empty());
    }

    #[test]
    fn previews_animation_enabled_state() {
        let preview = preview_window_animations_text(
            r#"
[core]
plugins = autostart animate command

[animate]
enabled = false
"#,
            true,
        );

        assert_eq!(preview.current, SnapshotValue::Off);
        assert_eq!(preview.status, AnimationApplyStatus::Ready);
        assert!(!preview.will_add_plugin);
    }

    #[test]
    fn appends_animate_plugin_safely_and_preserves_existing_plugins() {
        let updated = update_window_animations_text(
            r#"
[core]
plugins = autostart blur command

[animate]
enabled = false
"#,
            true,
        )
        .unwrap();

        assert!(updated.contains("plugins = autostart blur animate command"));
        assert!(updated.contains("enabled = true"));
        assert!(updated.contains("blur"));
        assert!(updated.contains("command"));
    }

    #[test]
    fn reads_wobbly_enabled_state_from_plugins() {
        let on = parse_wayfire_config(
            PathBuf::from("/tmp/wayfire.ini"),
            r#"
[core]
plugins = autostart move wobbly command
"#,
        );
        let off = parse_wayfire_config(
            PathBuf::from("/tmp/wayfire.ini"),
            r#"
[core]
plugins = autostart move command
"#,
        );

        assert_eq!(on.wobbly_windows, SnapshotValue::On);
        assert_eq!(off.wobbly_windows, SnapshotValue::Off);
    }

    #[test]
    fn malformed_plugins_line_makes_wobbly_state_unknown() {
        let snapshot = parse_wayfire_config(
            PathBuf::from("/tmp/wayfire.ini"),
            r#"
[core]
plugins autostart move wobbly command
"#,
        );

        assert_eq!(snapshot.wobbly_windows, SnapshotValue::Unknown);
    }

    #[test]
    fn reads_cube_enabled_state_from_plugins() {
        let on = parse_wayfire_config(
            PathBuf::from("/tmp/wayfire.ini"),
            r#"
[core]
plugins = autostart move cube command
"#,
        );
        let off = parse_wayfire_config(
            PathBuf::from("/tmp/wayfire.ini"),
            r#"
[core]
plugins = autostart move command
"#,
        );

        assert_eq!(on.cube_workspaces, SnapshotValue::On);
        assert_eq!(off.cube_workspaces, SnapshotValue::Off);
    }

    #[test]
    fn adding_cube_preserves_existing_plugin_tokens() {
        let updated = update_cube_workspaces_text(
            r#"
[core]
plugins = autostart blur command

[cube]
speed_spin_horiz = 0.02
"#,
            true,
        )
        .unwrap();

        assert!(updated.contains("plugins = autostart blur command cube"));
        assert!(updated.contains("blur"));
        assert!(updated.contains("command"));
        assert!(updated.contains("[cube]"));
        assert!(updated.contains("speed_spin_horiz = 0.02"));
    }

    #[test]
    fn adding_cube_restores_known_good_position_before_follow_focus() {
        let updated = update_cube_workspaces_text(
            r#"
[core]
plugins = autostart blur move resize vswitch oswitch vswipe expo grid animate idle switcher fast-switcher command decoration session-lock window-rules extra-gestures wm-actions follow-focus foreign-toplevel wobbly
"#,
            true,
        )
        .unwrap();

        assert!(updated.contains(
            "plugins = autostart blur move resize vswitch oswitch vswipe expo grid animate idle switcher fast-switcher command decoration session-lock window-rules extra-gestures wm-actions cube follow-focus foreign-toplevel wobbly"
        ));
    }

    #[test]
    fn adding_cube_restores_known_good_order_around_wm_actions() {
        let updated = update_cube_workspaces_text(
            r#"
[core]
plugins = autostart command wm-actions foreign-toplevel
"#,
            true,
        )
        .unwrap();

        assert!(updated.contains("plugins = autostart command wm-actions cube foreign-toplevel"));
    }

    #[test]
    fn removing_cube_preserves_existing_plugin_tokens() {
        let updated = update_cube_workspaces_text(
            r#"
[core]
plugins = autostart cube blur command

[cube]
speed_spin_horiz = 0.02
"#,
            false,
        )
        .unwrap();

        assert!(updated.contains("plugins = autostart blur command"));
        assert!(updated.contains("blur"));
        assert!(updated.contains("command"));
        assert!(!updated.contains("plugins = autostart cube"));
        assert!(updated.contains("[cube]"));
        assert!(updated.contains("speed_spin_horiz = 0.02"));
    }

    #[test]
    fn malformed_plugins_line_blocks_cube_apply() {
        let err = update_cube_workspaces_text(
            r#"
[core]
plugins autostart command
"#,
            true,
        )
        .unwrap_err();

        assert!(matches!(err, CubeApplyStatus::UnsupportedConfigState(_)));
    }

    #[test]
    fn unknown_plugin_tokens_still_append() {
        let mut plugins = vec!["autostart".to_string(), "command".to_string()];
        insert_plugin_token(&mut plugins, "local-test-plugin");

        assert_eq!(
            plugins,
            vec![
                "autostart".to_string(),
                "command".to_string(),
                "local-test-plugin".to_string()
            ]
        );
    }

    #[test]
    fn cube_apply_creates_backup_and_preserves_unrelated_text() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(
            &config,
            r#"
# header comment
[core]
plugins = autostart command

[cube]
speed_spin_horiz = 0.02

[command]
binding_terminal = <super> KEY_ENTER
command_terminal = alacritty
"#,
        )
        .unwrap();

        let result =
            WayfireConfigService::apply_cube_workspaces_path(&config, true, "20260520-130000")
                .unwrap();
        let updated = fs::read_to_string(&config).unwrap();

        assert!(result.backup_path.exists());
        assert!(updated.contains("# header comment"));
        assert!(updated.contains("[cube]"));
        assert!(updated.contains("speed_spin_horiz = 0.02"));
        assert!(updated.contains("[command]"));
        assert!(updated.contains("binding_terminal = <super> KEY_ENTER"));
        assert!(updated.contains("plugins = autostart command cube"));
    }

    #[test]
    fn adding_wobbly_preserves_existing_plugin_tokens() {
        let updated = update_wobbly_windows_text(
            r#"
[core]
plugins = autostart blur command

[animate]
enabled = true
"#,
            true,
        )
        .unwrap();

        assert!(updated.contains("plugins = autostart blur command wobbly"));
        assert!(updated.contains("blur"));
        assert!(updated.contains("command"));
        assert!(!updated.contains("[wobbly]"));
    }

    #[test]
    fn adding_wobbly_keeps_known_good_placement() {
        let updated = update_wobbly_windows_text(
            r#"
[core]
plugins = autostart command follow-focus foreign-toplevel
"#,
            true,
        )
        .unwrap();

        assert!(
            updated.contains("plugins = autostart command follow-focus foreign-toplevel wobbly")
        );
    }

    #[test]
    fn removing_wobbly_preserves_existing_plugin_tokens() {
        let updated = update_wobbly_windows_text(
            r#"
[core]
plugins = autostart wobbly blur command

[animate]
enabled = true
"#,
            false,
        )
        .unwrap();

        assert!(updated.contains("plugins = autostart blur command"));
        assert!(updated.contains("blur"));
        assert!(updated.contains("command"));
        assert!(!updated.contains("plugins = autostart wobbly"));
        assert!(!updated.contains("[wobbly]"));
    }

    #[test]
    fn malformed_plugins_line_blocks_wobbly_apply() {
        let err = update_wobbly_windows_text(
            r#"
[core]
plugins autostart command
"#,
            true,
        )
        .unwrap_err();

        assert!(matches!(err, WobblyApplyStatus::UnsupportedConfigState(_)));
    }

    #[test]
    fn duplicate_plugin_state_blocks_wobbly_apply() {
        let err = update_wobbly_windows_text(
            r#"
[core]
plugins = autostart wobbly command wobbly
"#,
            false,
        )
        .unwrap_err();

        assert!(matches!(err, WobblyApplyStatus::UnsupportedConfigState(_)));
    }

    #[test]
    fn wobbly_apply_creates_backup_and_preserves_unrelated_text() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(
            &config,
            r#"
# header comment
[core]
plugins = autostart command
#wobbly

[command]
binding_terminal = <super> KEY_ENTER
command_terminal = alacritty
"#,
        )
        .unwrap();

        let result =
            WayfireConfigService::apply_wobbly_windows_path(&config, true, "20260520-130000")
                .unwrap();
        let updated = fs::read_to_string(&config).unwrap();

        assert!(result.backup_path.exists());
        assert!(updated.contains("# header comment"));
        assert!(updated.contains("#wobbly"));
        assert!(updated.contains("[command]"));
        assert!(updated.contains("binding_terminal = <super> KEY_ENTER"));
        assert!(updated.contains("plugins = autostart command wobbly"));
        assert!(!updated.contains("[wobbly]"));
    }

    #[test]
    fn parses_workspace_speed_presets() {
        assert_eq!(
            workspace_speed_from_duration(150),
            WorkspaceSwitchSpeed::Preset(WorkspaceSpeedPreset::Fast)
        );
        assert_eq!(
            workspace_speed_from_duration(300),
            WorkspaceSwitchSpeed::Preset(WorkspaceSpeedPreset::Balanced)
        );
        assert_eq!(
            workspace_speed_from_duration(500),
            WorkspaceSwitchSpeed::Preset(WorkspaceSpeedPreset::Smooth)
        );
    }

    #[test]
    fn classifies_custom_workspace_speed() {
        assert_eq!(
            workspace_speed_from_duration(420),
            WorkspaceSwitchSpeed::Custom(420)
        );
    }

    #[test]
    fn missing_vswitch_duration_blocks_apply() {
        let preview = preview_workspace_switch_speed_text(
            r#"
[core]
plugins = autostart vswitch command

[vswitch]
wraparound = true
"#,
            WorkspaceSpeedPreset::Fast,
        );

        assert!(matches!(
            preview.status,
            WorkspaceSpeedApplyStatus::UnsupportedConfigState(_)
        ));
    }

    #[test]
    fn duplicate_vswitch_duration_blocks_apply() {
        let err = update_workspace_switch_speed_text(
            r#"
[vswitch]
duration = 300
wraparound = true
duration = 500
"#,
            WorkspaceSpeedPreset::Fast,
        )
        .unwrap_err();

        assert!(matches!(
            err,
            WorkspaceSpeedApplyStatus::UnsupportedConfigState(_)
        ));
    }

    #[test]
    fn malformed_vswitch_duration_blocks_apply() {
        let err = update_workspace_switch_speed_text(
            r#"
[vswitch]
duration = quick
wraparound = true
"#,
            WorkspaceSpeedPreset::Fast,
        )
        .unwrap_err();

        assert!(matches!(
            err,
            WorkspaceSpeedApplyStatus::UnsupportedConfigState(_)
        ));
    }

    #[test]
    fn updating_workspace_speed_preserves_wraparound_and_comments() {
        let updated = update_workspace_switch_speed_text(
            r#"
[vswitch]
# small QoL
duration = 300
wraparound = true
"#,
            WorkspaceSpeedPreset::Smooth,
        )
        .unwrap();

        assert!(updated.contains("# small QoL"));
        assert!(updated.contains("duration = 500"));
        assert!(updated.contains("wraparound = true"));
    }

    #[test]
    fn workspace_speed_apply_creates_backup_and_preserves_unrelated_text() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(
            &config,
            r#"
# header comment
[core]
plugins = autostart vswitch command

[vswitch]
# small QoL
duration = 300
wraparound = true

[command]
binding_terminal = <super> KEY_ENTER
"#,
        )
        .unwrap();

        let result = WayfireConfigService::apply_workspace_switch_speed_path(
            &config,
            WorkspaceSpeedPreset::Fast,
            "20260520-140000",
        )
        .unwrap();
        let updated = fs::read_to_string(&config).unwrap();

        assert!(result.backup_path.exists());
        assert_eq!(result.preset, WorkspaceSpeedPreset::Fast);
        assert!(updated.contains("# header comment"));
        assert!(updated.contains("# small QoL"));
        assert!(updated.contains("duration = 150"));
        assert!(updated.contains("wraparound = true"));
        assert!(updated.contains("[command]"));
        assert!(updated.contains("binding_terminal = <super> KEY_ENTER"));
    }

    #[test]
    fn parses_workspace_wraparound_true_false() {
        let on = parse_wayfire_config(
            PathBuf::from("/tmp/wayfire.ini"),
            r#"
[vswitch]
duration = 300
wraparound = true
"#,
        );
        let off = parse_wayfire_config(
            PathBuf::from("/tmp/wayfire.ini"),
            r#"
[vswitch]
duration = 300
wraparound = false
"#,
        );

        assert_eq!(on.workspace_wraparound, SnapshotValue::On);
        assert_eq!(off.workspace_wraparound, SnapshotValue::Off);
    }

    #[test]
    fn missing_vswitch_wraparound_blocks_apply() {
        let preview = preview_workspace_wraparound_text(
            r#"
[vswitch]
duration = 300
"#,
            false,
        );

        assert!(matches!(
            preview.status,
            WorkspaceWraparoundApplyStatus::UnsupportedConfigState(_)
        ));
    }

    #[test]
    fn duplicate_vswitch_wraparound_blocks_apply() {
        let err = update_workspace_wraparound_text(
            r#"
[vswitch]
duration = 300
wraparound = true
wraparound = false
"#,
            false,
        )
        .unwrap_err();

        assert!(matches!(
            err,
            WorkspaceWraparoundApplyStatus::UnsupportedConfigState(_)
        ));
    }

    #[test]
    fn malformed_vswitch_wraparound_blocks_apply() {
        let err = update_workspace_wraparound_text(
            r#"
[vswitch]
duration = 300
wraparound = maybe
"#,
            false,
        )
        .unwrap_err();

        assert!(matches!(
            err,
            WorkspaceWraparoundApplyStatus::UnsupportedConfigState(_)
        ));
    }

    #[test]
    fn updating_workspace_wraparound_preserves_duration_and_comments() {
        let updated = update_workspace_wraparound_text(
            r#"
[vswitch]
# small QoL
duration = 300
wraparound = true
"#,
            false,
        )
        .unwrap();

        assert!(updated.contains("# small QoL"));
        assert!(updated.contains("duration = 300"));
        assert!(updated.contains("wraparound = false"));
    }

    #[test]
    fn workspace_wraparound_apply_creates_backup_and_preserves_unrelated_text() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(
            &config,
            r#"
# header comment
[core]
plugins = autostart vswitch command

[vswitch]
# small QoL
duration = 300
wraparound = true

[command]
binding_terminal = <super> KEY_ENTER
"#,
        )
        .unwrap();

        let result = WayfireConfigService::apply_workspace_wraparound_path(
            &config,
            false,
            "20260521-150000",
        )
        .unwrap();
        let updated = fs::read_to_string(&config).unwrap();

        assert!(result.backup_path.exists());
        assert!(!result.enabled);
        assert!(updated.contains("# header comment"));
        assert!(updated.contains("# small QoL"));
        assert!(updated.contains("duration = 300"));
        assert!(updated.contains("wraparound = false"));
        assert!(updated.contains("[command]"));
        assert!(updated.contains("binding_terminal = <super> KEY_ENTER"));
    }

    #[test]
    fn malformed_plugins_line_blocks_animation_apply() {
        let err = update_window_animations_text(
            r#"
[core]
plugins autostart animate command

[animate]
enabled = false
"#,
            true,
        )
        .unwrap_err();

        assert!(matches!(
            err,
            AnimationApplyStatus::UnsupportedConfigState(_)
        ));
    }

    #[test]
    fn animation_apply_creates_backup_and_preserves_unrelated_text() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(
            &config,
            r#"
# header comment
[core]
plugins = autostart command

[animate]
# animation comment
enabled = false

[command]
binding_terminal = <super> KEY_ENTER
command_terminal = alacritty
"#,
        )
        .unwrap();

        let result =
            WayfireConfigService::apply_window_animations_path(&config, true, "20260520-120000")
                .unwrap();
        let updated = fs::read_to_string(&config).unwrap();

        assert!(result.backup_path.exists());
        assert!(result.plugin_added);
        assert!(updated.contains("# header comment"));
        assert!(updated.contains("# animation comment"));
        assert!(updated.contains("[command]"));
        assert!(updated.contains("binding_terminal = <super> KEY_ENTER"));
        assert!(updated.contains("plugins = autostart animate command"));
        assert!(updated.contains("enabled = true"));
    }

    #[test]
    fn missing_animate_section_is_unsupported() {
        let preview = preview_window_animations_text(
            r#"
[core]
plugins = autostart command
"#,
            true,
        );

        assert!(matches!(
            preview.status,
            AnimationApplyStatus::UnsupportedConfigState(_)
        ));
    }
}
