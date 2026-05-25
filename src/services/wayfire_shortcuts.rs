//! Wayfire shortcut preview/apply support for App Shortcuts.
//!
//! This service locates the current Wayfire config, parses the `[command]`
//! section conservatively, and reports preview/conflict status for the AIOS
//! intent shortcut set. Apply writes only AIOS-owned keys and never reloads
//! the compositor.

use std::{
    collections::{BTreeMap, BTreeSet},
    env, fmt, fs,
    path::{Path, PathBuf},
};

use crate::services::{
    intent_launcher::{AppIntentDefinition, AppIntentId, APP_INTENTS},
    intent_prefs::PreferredIntentApp,
};

const AIOS_BINDING_PREFIX: &str = "binding_aios_";
const AIOS_REPEATABLE_BINDING_PREFIX: &str = "repeatable_binding_aios_";
const AIOS_COMMAND_PREFIX: &str = "command_aios_";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WayfirePreviewStatus {
    Ready,
    MissingPreferredApp,
    ConflictWithExisting { binding_key: String },
    AlreadyManaged,
    UnsupportedConfigState { reason: String },
    InternalConflict { binding: String },
}

impl WayfirePreviewStatus {
    pub fn label(&self) -> String {
        match self {
            Self::Ready => "Ready".to_string(),
            Self::MissingPreferredApp => "Missing preferred app".to_string(),
            Self::ConflictWithExisting { binding_key } => {
                format!("Conflict with existing Wayfire binding ({binding_key})")
            }
            Self::AlreadyManaged => "Already AIOS-managed".to_string(),
            Self::UnsupportedConfigState { .. } => "Unsupported config state".to_string(),
            Self::InternalConflict { .. } => "Internal AIOS binding conflict".to_string(),
        }
    }

    pub fn is_warning(&self) -> bool {
        !matches!(self, Self::Ready | Self::AlreadyManaged)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WayfireShortcutPreview {
    pub intent: AppIntentId,
    pub binding_key: String,
    pub binding_value: String,
    pub command_key: String,
    pub command_value: String,
    pub status: WayfirePreviewStatus,
}

#[derive(Debug, Clone)]
pub struct WayfireShortcutPreviewSet {
    pub previews: BTreeMap<AppIntentId, WayfireShortcutPreview>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WayfireApplyResult {
    pub config_path: PathBuf,
    pub backup_path: PathBuf,
    pub inserted: usize,
    pub updated: usize,
}

impl WayfireApplyResult {
    pub fn written_count(&self) -> usize {
        self.inserted + self.updated
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WayfireApplyError {
    BlockedPreview {
        intent: AppIntentId,
        status: WayfirePreviewStatus,
    },
    StalePreview,
    UnsupportedConfigState {
        reason: String,
    },
    ReadFailed {
        path: PathBuf,
        reason: String,
    },
    BackupFailed {
        path: PathBuf,
        reason: String,
    },
    WriteFailed {
        path: PathBuf,
        reason: String,
    },
}

impl fmt::Display for WayfireApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BlockedPreview { intent, status } => {
                write!(
                    f,
                    "Cannot apply {} yet: {}.",
                    intent_label(*intent),
                    status.label()
                )
            }
            Self::StalePreview => write!(
                f,
                "Shortcut preview changed before apply. Review the preview and try again."
            ),
            Self::UnsupportedConfigState { reason } => {
                write!(f, "Wayfire config cannot be safely updated: {reason}")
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedCommandSection {
    bindings: Vec<ParsedBinding>,
    commands: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedBinding {
    key: String,
    value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ParseError {
    MalformedCommandLine(String),
}

impl ParseError {
    fn message(&self) -> String {
        match self {
            Self::MalformedCommandLine(line) => {
                format!("Malformed [command] line: `{line}`")
            }
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct WayfireShortcutsService;

impl WayfireShortcutsService {
    pub fn config_path(&self) -> PathBuf {
        default_wayfire_config_path()
    }

    pub fn preview(
        &self,
        preferences: &BTreeMap<AppIntentId, PreferredIntentApp>,
    ) -> WayfireShortcutPreviewSet {
        let config_path = self.config_path();
        Self::preview_with_path(preferences, &config_path)
    }

    pub fn preview_with_path(
        preferences: &BTreeMap<AppIntentId, PreferredIntentApp>,
        config_path: &Path,
    ) -> WayfireShortcutPreviewSet {
        Self::preview_with_runtime_path_result(
            preferences,
            config_path,
            current_runtime_executable_path(),
        )
    }

    #[cfg(test)]
    fn preview_with_runtime_path(
        preferences: &BTreeMap<AppIntentId, PreferredIntentApp>,
        config_path: &Path,
        runtime_executable: &Path,
    ) -> WayfireShortcutPreviewSet {
        Self::preview_with_runtime_path_result(
            preferences,
            config_path,
            validate_runtime_executable_path(runtime_executable),
        )
    }

    fn preview_with_runtime_path_result(
        preferences: &BTreeMap<AppIntentId, PreferredIntentApp>,
        config_path: &Path,
        runtime_executable: Result<PathBuf, String>,
    ) -> WayfireShortcutPreviewSet {
        let parsed = parse_wayfire_command_section(config_path);
        let internal_conflicts = internal_binding_conflicts();
        let mut previews = BTreeMap::new();

        for intent in APP_INTENTS.iter().copied() {
            let binding_key = format!("{AIOS_BINDING_PREFIX}{}", intent.stable_id);
            let command_key = format!("{AIOS_COMMAND_PREFIX}{}", intent.stable_id);
            let binding_value = default_wayfire_binding(intent);
            let command_value = runtime_executable
                .as_ref()
                .map(|path| runtime_command_value(path, intent.id))
                .unwrap_or_else(|_| format!("aios-pkg intent {}", cli_intent_id(intent.id)));
            let status = if internal_conflicts.contains(&binding_value) {
                WayfirePreviewStatus::InternalConflict {
                    binding: binding_value.clone(),
                }
            } else if let Err(reason) = &runtime_executable {
                WayfirePreviewStatus::UnsupportedConfigState {
                    reason: reason.clone(),
                }
            } else if !has_valid_preferred_app(preferences, intent.id) {
                WayfirePreviewStatus::MissingPreferredApp
            } else {
                match &parsed {
                    Err(err) => WayfirePreviewStatus::UnsupportedConfigState {
                        reason: err.message(),
                    },
                    Ok(command_section) => preview_status_for_binding(
                        command_section,
                        &binding_key,
                        &command_key,
                        &binding_value,
                    ),
                }
            };

            previews.insert(
                intent.id,
                WayfireShortcutPreview {
                    intent: intent.id,
                    binding_key,
                    binding_value,
                    command_key,
                    command_value,
                    status,
                },
            );
        }

        WayfireShortcutPreviewSet { previews }
    }

    pub fn apply(
        &self,
        preferences: &BTreeMap<AppIntentId, PreferredIntentApp>,
        expected_statuses: &BTreeMap<AppIntentId, WayfirePreviewStatus>,
    ) -> Result<WayfireApplyResult, WayfireApplyError> {
        Self::apply_with_path(preferences, expected_statuses, &self.config_path())
    }

    pub fn apply_with_path(
        preferences: &BTreeMap<AppIntentId, PreferredIntentApp>,
        expected_statuses: &BTreeMap<AppIntentId, WayfirePreviewStatus>,
        config_path: &Path,
    ) -> Result<WayfireApplyResult, WayfireApplyError> {
        Self::apply_with_timestamp(
            preferences,
            expected_statuses,
            config_path,
            &chrono::Local::now().format("%Y%m%d-%H%M%S").to_string(),
        )
    }

    fn apply_with_timestamp(
        preferences: &BTreeMap<AppIntentId, PreferredIntentApp>,
        expected_statuses: &BTreeMap<AppIntentId, WayfirePreviewStatus>,
        config_path: &Path,
        timestamp: &str,
    ) -> Result<WayfireApplyResult, WayfireApplyError> {
        let preview = Self::preview_with_path(preferences, config_path);
        let current_statuses = preview_statuses(&preview.previews);
        if &current_statuses != expected_statuses {
            return Err(WayfireApplyError::StalePreview);
        }
        validate_preview_safe(&preview.previews)?;

        let body = if config_path.exists() {
            fs::read_to_string(config_path).map_err(|err| WayfireApplyError::ReadFailed {
                path: config_path.to_path_buf(),
                reason: err.to_string(),
            })?
        } else {
            String::new()
        };

        if let Err(err) = parse_wayfire_command_section_text(&body) {
            return Err(WayfireApplyError::UnsupportedConfigState {
                reason: err.message(),
            });
        }

        let backup_path = backup_path_for(config_path, timestamp);
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent).map_err(|err| WayfireApplyError::WriteFailed {
                path: config_path.to_path_buf(),
                reason: err.to_string(),
            })?;
        }
        if config_path.exists() {
            fs::copy(config_path, &backup_path).map_err(|err| WayfireApplyError::BackupFailed {
                path: backup_path.clone(),
                reason: err.to_string(),
            })?;
        } else {
            fs::write(&backup_path, "").map_err(|err| WayfireApplyError::BackupFailed {
                path: backup_path.clone(),
                reason: err.to_string(),
            })?;
        }

        let entries = desired_entries(&preview.previews);
        let (updated_body, inserted, updated) = upsert_aios_command_entries(&body, &entries);
        write_config_atomically(config_path, &updated_body)?;

        Ok(WayfireApplyResult {
            config_path: config_path.to_path_buf(),
            backup_path,
            inserted,
            updated,
        })
    }
}

fn has_valid_preferred_app(
    preferences: &BTreeMap<AppIntentId, PreferredIntentApp>,
    intent: AppIntentId,
) -> bool {
    preferences
        .get(&intent)
        .map(|pref| pref.desktop_path.exists())
        .unwrap_or(false)
}

fn default_wayfire_binding(intent: AppIntentDefinition) -> String {
    match intent
        .default_shortcut
        .rsplit('+')
        .next()
        .unwrap_or_default()
    {
        "A" => "<super> KEY_A".to_string(),
        "B" => "<super> KEY_B".to_string(),
        "F" => "<super> KEY_F".to_string(),
        "M" => "<super> KEY_M".to_string(),
        "T" => "<super> KEY_T".to_string(),
        suffix => format!("<super> KEY_{}", suffix.to_uppercase()),
    }
}

fn cli_intent_id(intent: AppIntentId) -> &'static str {
    match intent {
        AppIntentId::AiAssistant => "ai-assistant",
        _ => APP_INTENTS
            .iter()
            .find(|definition| definition.id == intent)
            .map(|definition| definition.stable_id)
            .unwrap_or("browser"),
    }
}

fn current_runtime_executable_path() -> Result<PathBuf, String> {
    let path = env::current_exe()
        .map_err(|err| format!("Could not resolve the running AIOS executable: {err}"))?;
    validate_runtime_executable_path(&path)
}

fn validate_runtime_executable_path(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err(format!(
            "AIOS runtime command path must be absolute, got {}",
            path.display()
        ));
    }
    Ok(path.to_path_buf())
}

fn runtime_command_value(runtime_executable: &Path, intent: AppIntentId) -> String {
    format!(
        "{} intent {}",
        runtime_executable.display(),
        cli_intent_id(intent)
    )
}

fn intent_label(intent: AppIntentId) -> &'static str {
    APP_INTENTS
        .iter()
        .find(|definition| definition.id == intent)
        .map(|definition| definition.label)
        .unwrap_or("Shortcut")
}

fn preview_status_for_binding(
    parsed: &ParsedCommandSection,
    binding_key: &str,
    command_key: &str,
    binding_value: &str,
) -> WayfirePreviewStatus {
    let has_managed_binding = parsed.bindings.iter().any(|binding| {
        binding.key == binding_key
            || binding.key == binding_key.replacen("binding_", "repeatable_binding_", 1)
    });
    let has_managed_command = parsed.commands.contains_key(command_key);
    if has_managed_binding || has_managed_command {
        return WayfirePreviewStatus::AlreadyManaged;
    }

    if let Some(conflict) = parsed.bindings.iter().find(|binding| {
        normalize_binding(&binding.value) == normalize_binding(binding_value)
            && !binding.key.starts_with(AIOS_BINDING_PREFIX)
            && !binding.key.starts_with(AIOS_REPEATABLE_BINDING_PREFIX)
    }) {
        return WayfirePreviewStatus::ConflictWithExisting {
            binding_key: conflict.key.clone(),
        };
    }

    WayfirePreviewStatus::Ready
}

fn validate_preview_safe(
    previews: &BTreeMap<AppIntentId, WayfireShortcutPreview>,
) -> Result<(), WayfireApplyError> {
    for (intent, preview) in previews {
        match preview.status {
            WayfirePreviewStatus::Ready | WayfirePreviewStatus::AlreadyManaged => {}
            _ => {
                return Err(WayfireApplyError::BlockedPreview {
                    intent: *intent,
                    status: preview.status.clone(),
                });
            }
        }
    }
    Ok(())
}

fn preview_statuses(
    previews: &BTreeMap<AppIntentId, WayfireShortcutPreview>,
) -> BTreeMap<AppIntentId, WayfirePreviewStatus> {
    previews
        .iter()
        .map(|(intent, preview)| (*intent, preview.status.clone()))
        .collect()
}

fn desired_entries(
    previews: &BTreeMap<AppIntentId, WayfireShortcutPreview>,
) -> BTreeMap<String, String> {
    let mut entries = BTreeMap::new();
    for preview in previews.values() {
        entries.insert(preview.binding_key.clone(), preview.binding_value.clone());
        entries.insert(preview.command_key.clone(), preview.command_value.clone());
    }
    entries
}

fn upsert_aios_command_entries(
    body: &str,
    entries: &BTreeMap<String, String>,
) -> (String, usize, usize) {
    let had_trailing_newline = body.ends_with('\n');
    let mut lines: Vec<String> = body.lines().map(str::to_string).collect();
    let mut in_command = false;
    let mut command_start: Option<usize> = None;
    let mut command_end: Option<usize> = None;
    let mut seen_keys = BTreeSet::new();
    let mut updated = 0usize;

    for (index, line) in lines.iter_mut().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_command && command_end.is_none() {
                command_end = Some(index);
            }
            in_command = trimmed == "[command]";
            if in_command {
                command_start = Some(index);
            }
            continue;
        }
        if !in_command {
            continue;
        }

        let Some((key, _value)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if !is_aios_owned_key(key) {
            continue;
        }
        let Some(new_value) = entries.get(key) else {
            continue;
        };
        seen_keys.insert(key.to_string());
        let replacement = format!("{key} = {new_value}");
        if *line != replacement {
            *line = replacement;
            updated += 1;
        }
    }

    let missing = entries
        .iter()
        .filter(|(key, _)| !seen_keys.contains(*key))
        .map(|(key, value)| format!("{key} = {value}"))
        .collect::<Vec<_>>();
    let inserted = missing.len();

    if inserted > 0 {
        if let Some(start) = command_start {
            let insert_at = command_end.unwrap_or(lines.len());
            let mut block = Vec::new();
            if insert_at > start + 1
                && lines
                    .get(insert_at.saturating_sub(1))
                    .map(|line| !line.trim().is_empty())
                    .unwrap_or(false)
            {
                block.push(String::new());
            }
            block.push("# AIOS Hub managed app shortcuts".to_string());
            block.extend(missing);
            lines.splice(insert_at..insert_at, block);
        } else {
            if !lines.is_empty()
                && lines
                    .last()
                    .map(|line| !line.trim().is_empty())
                    .unwrap_or(false)
            {
                lines.push(String::new());
            }
            lines.push("[command]".to_string());
            lines.push("# AIOS Hub managed app shortcuts".to_string());
            lines.extend(missing);
        }
    }

    let mut output = lines.join("\n");
    if had_trailing_newline || !output.is_empty() {
        output.push('\n');
    }
    (output, inserted, updated)
}

fn is_aios_owned_key(key: &str) -> bool {
    key.starts_with(AIOS_BINDING_PREFIX)
        || key.starts_with(AIOS_REPEATABLE_BINDING_PREFIX)
        || key.starts_with(AIOS_COMMAND_PREFIX)
}

fn backup_path_for(config_path: &Path, timestamp: &str) -> PathBuf {
    let file_name = config_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("wayfire.ini");
    config_path.with_file_name(format!("{file_name}.aios-shortcuts-backup-{timestamp}"))
}

fn write_config_atomically(path: &Path, body: &str) -> Result<(), WayfireApplyError> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("wayfire.ini");
    let temp_path = parent.join(format!(".{file_name}.aios-shortcuts.tmp"));
    fs::write(&temp_path, body).map_err(|err| WayfireApplyError::WriteFailed {
        path: temp_path.clone(),
        reason: err.to_string(),
    })?;
    fs::rename(&temp_path, path).map_err(|err| WayfireApplyError::WriteFailed {
        path: path.to_path_buf(),
        reason: err.to_string(),
    })
}

fn normalize_binding(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

fn internal_binding_conflicts() -> BTreeSet<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for intent in APP_INTENTS.iter().copied() {
        let binding = default_wayfire_binding(intent);
        *counts.entry(binding).or_default() += 1;
    }
    counts
        .into_iter()
        .filter_map(|(binding, count)| (count > 1).then_some(binding))
        .collect()
}

fn parse_wayfire_command_section(path: &Path) -> Result<ParsedCommandSection, ParseError> {
    if !path.exists() {
        return Ok(ParsedCommandSection {
            bindings: Vec::new(),
            commands: BTreeMap::new(),
        });
    }

    let data = fs::read_to_string(path)
        .map_err(|err| ParseError::MalformedCommandLine(err.to_string()))?;
    parse_wayfire_command_section_text(&data)
}

fn parse_wayfire_command_section_text(data: &str) -> Result<ParsedCommandSection, ParseError> {
    let mut bindings = Vec::new();
    let mut commands = BTreeMap::new();
    let mut in_command = false;

    for line in data.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_command = trimmed == "[command]";
            continue;
        }
        if !in_command {
            continue;
        }

        if trimmed.starts_with("binding_")
            || trimmed.starts_with("repeatable_binding_")
            || trimmed.starts_with("command_")
        {
            let Some((key, value)) = trimmed.split_once('=') else {
                return Err(ParseError::MalformedCommandLine(trimmed.to_string()));
            };
            let key = key.trim().to_string();
            let value = value.trim().to_string();
            if key.starts_with("binding_") || key.starts_with("repeatable_binding_") {
                bindings.push(ParsedBinding { key, value });
            } else {
                commands.insert(key, value);
            }
        }
    }

    Ok(ParsedCommandSection { bindings, commands })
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

    fn valid_preferences(dir: &Path) -> BTreeMap<AppIntentId, PreferredIntentApp> {
        let mut prefs = BTreeMap::new();
        for intent in APP_INTENTS {
            let desktop = dir.join(format!("{}.desktop", intent.stable_id));
            fs::write(&desktop, "[Desktop Entry]\nType=Application\nExec=test\n").unwrap();
            prefs.insert(
                intent.id,
                PreferredIntentApp {
                    desktop_path: desktop,
                },
            );
        }
        prefs
    }

    fn expected_statuses(
        prefs: &BTreeMap<AppIntentId, PreferredIntentApp>,
        config: &Path,
    ) -> BTreeMap<AppIntentId, WayfirePreviewStatus> {
        preview_statuses(&WayfireShortcutsService::preview_with_path(prefs, config).previews)
    }

    fn current_runtime_command(intent: AppIntentId) -> String {
        runtime_command_value(&env::current_exe().unwrap(), intent)
    }

    #[test]
    fn parses_command_bindings_and_commands() {
        let parsed = parse_wayfire_command_section_text(
            r#"
[command]
binding_terminal = <super> KEY_ENTER
repeatable_binding_zoom = <super> KEY_EQUAL
command_terminal = alacritty
"#,
        )
        .unwrap();

        assert_eq!(parsed.bindings.len(), 2);
        assert_eq!(
            parsed.commands.get("command_terminal"),
            Some(&"alacritty".to_string())
        );
    }

    #[test]
    fn detects_non_aios_binding_conflict() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(
            &config,
            r#"
[command]
binding_browser = <super> KEY_B
command_browser = brave
"#,
        )
        .unwrap();
        let mut prefs = BTreeMap::new();
        let desktop = dir.path().join("browser.desktop");
        fs::write(&desktop, "[Desktop Entry]\nType=Application\nExec=brave\n").unwrap();
        prefs.insert(
            AppIntentId::Browser,
            PreferredIntentApp {
                desktop_path: desktop,
            },
        );

        let preview = WayfireShortcutsService::preview_with_path(&prefs, &config);
        let browser = preview.previews.get(&AppIntentId::Browser).unwrap();
        assert!(matches!(
            browser.status,
            WayfirePreviewStatus::ConflictWithExisting { .. }
        ));
    }

    #[test]
    fn recognizes_existing_aios_managed_binding() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(
            &config,
            r#"
[command]
binding_aios_browser = <super> KEY_B
command_aios_browser = aios-pkg intent browser
"#,
        )
        .unwrap();
        let mut prefs = BTreeMap::new();
        let desktop = dir.path().join("browser.desktop");
        fs::write(&desktop, "[Desktop Entry]\nType=Application\nExec=brave\n").unwrap();
        prefs.insert(
            AppIntentId::Browser,
            PreferredIntentApp {
                desktop_path: desktop,
            },
        );

        let preview = WayfireShortcutsService::preview_with_path(&prefs, &config);
        let browser = preview.previews.get(&AppIntentId::Browser).unwrap();
        assert_eq!(browser.status, WayfirePreviewStatus::AlreadyManaged);
    }

    #[test]
    fn malformed_command_line_fails_safe() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(
            &config,
            r#"
[command]
binding_browser <super> KEY_B
"#,
        )
        .unwrap();
        let mut prefs = BTreeMap::new();
        let desktop = dir.path().join("browser.desktop");
        fs::write(&desktop, "[Desktop Entry]\nType=Application\nExec=brave\n").unwrap();
        prefs.insert(
            AppIntentId::Browser,
            PreferredIntentApp {
                desktop_path: desktop,
            },
        );

        let preview = WayfireShortcutsService::preview_with_path(&prefs, &config);
        let browser = preview.previews.get(&AppIntentId::Browser).unwrap();
        assert!(matches!(
            browser.status,
            WayfirePreviewStatus::UnsupportedConfigState { .. }
        ));
    }

    #[test]
    fn apply_preserves_unrelated_command_keys_and_comments() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(
            &config,
            r#"
[core]
plugins = command

[command]
# Existing user shortcut
binding_terminal = <super> KEY_ENTER
command_terminal = alacritty
"#,
        )
        .unwrap();
        let prefs = valid_preferences(dir.path());
        let expected = expected_statuses(&prefs, &config);

        let result = WayfireShortcutsService::apply_with_timestamp(
            &prefs,
            &expected,
            &config,
            "20260519-180000",
        )
        .unwrap();
        let updated = fs::read_to_string(&config).unwrap();

        assert!(updated.contains("# Existing user shortcut"));
        assert!(updated.contains("binding_terminal = <super> KEY_ENTER"));
        assert!(updated.contains("command_terminal = alacritty"));
        assert!(updated.contains("binding_aios_browser = <super> KEY_B"));
        assert!(updated.contains(&format!(
            "command_aios_browser = {}",
            current_runtime_command(AppIntentId::Browser)
        )));
        assert!(result.backup_path.exists());
    }

    #[test]
    fn apply_updates_existing_aios_keys_in_place() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(
            &config,
            r#"
[command]
binding_aios_browser = <super> KEY_X
command_aios_browser = old-browser-command
"#,
        )
        .unwrap();
        let prefs = valid_preferences(dir.path());
        let expected = expected_statuses(&prefs, &config);

        WayfireShortcutsService::apply_with_timestamp(
            &prefs,
            &expected,
            &config,
            "20260519-180001",
        )
        .unwrap();
        let updated = fs::read_to_string(&config).unwrap();

        assert!(updated.contains("binding_aios_browser = <super> KEY_B"));
        assert!(updated.contains(&format!(
            "command_aios_browser = {}",
            current_runtime_command(AppIntentId::Browser)
        )));
        assert!(!updated.contains("old-browser-command"));
        assert_eq!(updated.matches("binding_aios_browser").count(), 1);
    }

    #[test]
    fn apply_creates_command_section_if_missing() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(&config, "[core]\nplugins = autostart command\n").unwrap();
        let prefs = valid_preferences(dir.path());
        let expected = expected_statuses(&prefs, &config);

        WayfireShortcutsService::apply_with_timestamp(
            &prefs,
            &expected,
            &config,
            "20260519-180002",
        )
        .unwrap();
        let updated = fs::read_to_string(&config).unwrap();

        assert!(updated.contains("[core]\nplugins = autostart command"));
        assert!(updated.contains("[command]"));
        assert!(updated.contains("binding_aios_terminal = <super> KEY_T"));
        assert!(updated.contains(&format!(
            "command_aios_terminal = {}",
            current_runtime_command(AppIntentId::Terminal)
        )));
    }

    #[test]
    fn apply_blocks_non_aios_conflict() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(
            &config,
            r#"
[command]
binding_browser = <super> KEY_B
command_browser = brave
"#,
        )
        .unwrap();
        let prefs = valid_preferences(dir.path());
        let expected = expected_statuses(&prefs, &config);

        let err = WayfireShortcutsService::apply_with_timestamp(
            &prefs,
            &expected,
            &config,
            "20260519-180003",
        )
        .unwrap_err();

        assert!(matches!(err, WayfireApplyError::BlockedPreview { .. }));
        let unchanged = fs::read_to_string(&config).unwrap();
        assert!(!unchanged.contains("binding_aios_browser"));
    }

    #[test]
    fn apply_blocks_missing_preferred_app() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(&config, "[command]\n").unwrap();
        let prefs = BTreeMap::new();
        let expected = expected_statuses(&prefs, &config);

        let err = WayfireShortcutsService::apply_with_timestamp(
            &prefs,
            &expected,
            &config,
            "20260519-180004",
        )
        .unwrap_err();

        assert!(matches!(
            err,
            WayfireApplyError::BlockedPreview {
                status: WayfirePreviewStatus::MissingPreferredApp,
                ..
            }
        ));
    }

    #[test]
    fn backup_path_lives_beside_config() {
        let path = Path::new("/home/robert/.config/wayfire.ini");
        assert_eq!(
            backup_path_for(path, "20260519-180005"),
            PathBuf::from("/home/robert/.config/wayfire.ini.aios-shortcuts-backup-20260519-180005")
        );
    }

    #[test]
    fn generated_commands_use_intent_runtime_only() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(&config, "[command]\n").unwrap();
        let prefs = valid_preferences(dir.path());
        let runtime_path = dir.path().join("target/debug/aios-pkg");
        fs::create_dir_all(runtime_path.parent().unwrap()).unwrap();
        fs::write(&runtime_path, "").unwrap();
        let preview =
            WayfireShortcutsService::preview_with_runtime_path(&prefs, &config, &runtime_path);

        for preview in preview.previews.values() {
            assert!(preview
                .command_value
                .starts_with(runtime_path.to_str().unwrap()));
            assert!(preview.command_value.contains(" intent "));
            assert!(!preview.command_value.contains("Exec="));
        }
        let assistant = preview.previews.get(&AppIntentId::AiAssistant).unwrap();
        assert_eq!(
            assistant.command_value,
            format!("{} intent ai-assistant", runtime_path.display())
        );
    }

    #[test]
    fn generated_command_requires_absolute_runtime_path() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("wayfire.ini");
        fs::write(&config, "[command]\n").unwrap();
        let prefs = valid_preferences(dir.path());
        let relative_path = Path::new("target/debug/aios-pkg");
        let preview =
            WayfireShortcutsService::preview_with_runtime_path(&prefs, &config, relative_path);

        let browser = preview.previews.get(&AppIntentId::Browser).unwrap();
        assert!(matches!(
            browser.status,
            WayfirePreviewStatus::UnsupportedConfigState { .. }
        ));
    }
}
