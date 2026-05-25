use std::{
    collections::BTreeMap,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::Instant,
};

use crossterm::event::KeyCode;

use crate::{
    features::apps::{
        discovery::{discover_system_apps, DiscoveryStats},
        state::{DiscoveredApp, DiscoveredSource},
    },
    services::{
        intent_launcher::{
            match_intent_candidate, AppIntentDefinition, AppIntentId, IntentCandidateMatch,
            IntentCandidateSource, APP_INTENTS,
        },
        intent_prefs::{IntentPrefsService, PreferredIntentApp},
        wayfire_shortcuts::{
            WayfireApplyError, WayfireApplyResult, WayfirePreviewStatus, WayfireShortcutPreview,
            WayfireShortcutsService,
        },
    },
};

#[derive(Debug)]
struct ShortcutsDiscoveryResult {
    apps: Vec<DiscoveredApp>,
    stats: DiscoveryStats,
    elapsed_ms: u128,
}

#[derive(Debug, Clone)]
pub struct IntentRow {
    pub intent: AppIntentDefinition,
    pub candidate_count: usize,
    pub preferred_label: String,
    pub preferred_missing: bool,
    pub binding_status_label: String,
    pub binding_status_warning: bool,
}

#[derive(Debug, Clone)]
pub struct RankedCandidate {
    pub name: String,
    pub desktop_path: std::path::PathBuf,
    pub score: u16,
    pub reason: &'static str,
    pub confidence: &'static str,
    pub identity_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShortcutsDialog {
    None,
    CandidatePicker {
        intent: AppIntentId,
    },
    ApplyConfirm {
        expected_statuses: BTreeMap<AppIntentId, WayfirePreviewStatus>,
    },
}

#[derive(Debug)]
pub struct ShortcutsState {
    pub selected_intent: usize,
    pub discovered_apps: Vec<DiscoveredApp>,
    pub last_refresh: Option<Instant>,
    pub refresh_in_progress: bool,
    pub status: String,
    pub dialog: ShortcutsDialog,
    pub picker_filter: String,
    pub picker_selected: usize,
    pub picker_message: Option<String>,
    preferences: BTreeMap<AppIntentId, PreferredIntentApp>,
    prefs_service: IntentPrefsService,
    wayfire_service: WayfireShortcutsService,
    wayfire_preview: BTreeMap<AppIntentId, WayfireShortcutPreview>,
    discovery_task: Option<Receiver<ShortcutsDiscoveryResult>>,
}

impl Default for ShortcutsState {
    fn default() -> Self {
        let prefs_service = IntentPrefsService;
        let (preferences, status) = match prefs_service.load() {
            Ok(prefs) => (prefs.intents, None),
            Err(err) => (
                BTreeMap::new(),
                Some(format!(
                    "App shortcut preferences could not be loaded. {err}"
                )),
            ),
        };

        Self {
            selected_intent: 0,
            discovered_apps: Vec::new(),
            last_refresh: None,
            refresh_in_progress: false,
            status: status.unwrap_or_else(|| {
                "Choose a preferred app for each shortcut role. Press r to scan installed apps."
                    .to_string()
            }),
            dialog: ShortcutsDialog::None,
            picker_filter: String::new(),
            picker_selected: 0,
            picker_message: None,
            preferences,
            prefs_service,
            wayfire_service: WayfireShortcutsService,
            wayfire_preview: BTreeMap::new(),
            discovery_task: None,
        }
    }
}

impl ShortcutsState {
    pub fn enter_module(&mut self) {
        if let Err(err) = self.reload_preferences() {
            self.status = err;
            self.refresh_wayfire_preview();
        } else if self.discovered_apps.is_empty() && !self.refresh_in_progress {
            self.refresh_wayfire_preview();
            self.refresh();
            return;
        } else {
            self.refresh_wayfire_preview();
            self.status = "Preferred apps are user-owned. Press Enter to choose one or r to refresh app discovery.".to_string();
        }
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Option<String> {
        match &self.dialog {
            ShortcutsDialog::CandidatePicker { .. } => self.handle_picker_key(code),
            ShortcutsDialog::ApplyConfirm { .. } => self.handle_apply_key(code),
            ShortcutsDialog::None => self.handle_main_key(code),
        }
    }

    pub fn tick(&mut self) -> Option<String> {
        let Some(rx) = self.discovery_task.as_ref() else {
            return None;
        };

        match rx.try_recv() {
            Ok(result) => {
                self.discovery_task = None;
                self.refresh_in_progress = false;
                self.discovered_apps = result.apps;
                self.last_refresh = Some(Instant::now());
                self.refresh_wayfire_preview();
                self.status = format!(
                    "Loaded {} app candidates across {} shortcut roles in {}ms.",
                    self.discovered_apps.len(),
                    APP_INTENTS.len(),
                    result.elapsed_ms
                );
                Some(format!(
                    "{} Scanned {} desktop entries, accepted {}.",
                    self.status, result.stats.scanned, result.stats.accepted
                ))
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.discovery_task = None;
                self.refresh_in_progress = false;
                self.status =
                    "App shortcut discovery stopped before returning results.".to_string();
                Some(self.status.clone())
            }
        }
    }

    pub fn footer_hint(&self) -> &'static str {
        match &self.dialog {
            ShortcutsDialog::None => {
                "Shortcuts: ↑↓ = roles   Enter = choose app   a = apply bindings   r = refresh discovery   Esc = hub"
            }
            ShortcutsDialog::CandidatePicker { .. } => {
                "App picker: type = filter   ↑↓ = choose   Enter = save   Esc = cancel"
            }
            ShortcutsDialog::ApplyConfirm { .. } => {
                "Apply shortcuts: Enter = write AIOS keys   Esc = cancel"
            }
        }
    }

    pub fn can_leave_module(&self) -> bool {
        matches!(&self.dialog, ShortcutsDialog::None)
    }

    pub fn rows(&self) -> Vec<IntentRow> {
        APP_INTENTS
            .iter()
            .copied()
            .map(|intent| {
                let candidate_count = self.candidates_for_intent(intent.id).len();
                let (preferred_label, preferred_missing) = self.preferred_label(intent.id);
                let (binding_status_label, binding_status_warning) = self.binding_status(intent.id);
                IntentRow {
                    intent,
                    candidate_count,
                    preferred_label,
                    preferred_missing,
                    binding_status_label,
                    binding_status_warning,
                }
            })
            .collect()
    }

    pub fn selected_label(&self) -> String {
        self.rows()
            .get(self.selected_intent)
            .map(|row| format!("Selected role: {}", row.intent.label))
            .unwrap_or_else(|| "Selected role: none".to_string())
    }

    pub fn phase_note(&self) -> &'static str {
        "Intent runtime is live. Wayfire preview is read-only for now, and compositor writes stay deferred."
    }

    pub fn discovery_state_label(&self) -> String {
        if self.refresh_in_progress {
            "Discovery: Loading apps...".to_string()
        } else if self.last_refresh.is_some() {
            format!("Discovery: Loaded {} apps", self.discovered_apps.len())
        } else {
            "Discovery: Not loaded yet".to_string()
        }
    }

    pub fn last_refresh_label(&self) -> String {
        match self.last_refresh {
            Some(last_refresh) => format!("{}s ago", last_refresh.elapsed().as_secs()),
            None => "never".to_string(),
        }
    }

    pub fn selected_intent_definition(&self) -> AppIntentDefinition {
        APP_INTENTS
            .get(self.selected_intent)
            .copied()
            .unwrap_or(APP_INTENTS[0])
    }

    pub fn picker_candidates(&self) -> Vec<RankedCandidate> {
        let ShortcutsDialog::CandidatePicker { intent } = &self.dialog else {
            return Vec::new();
        };
        let filter = self.picker_filter.trim().to_lowercase();
        let mut candidates = self.candidates_for_intent(*intent);
        if !filter.is_empty() {
            candidates.retain(|candidate| {
                let desktop = candidate
                    .desktop_path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or_default()
                    .to_lowercase();
                candidate.name.to_lowercase().contains(&filter) || desktop.contains(&filter)
            });
        }
        candidates
    }

    pub fn picker_title(&self) -> String {
        match &self.dialog {
            ShortcutsDialog::CandidatePicker { intent } => {
                format!("Choose app for {}", self.intent_label(*intent))
            }
            ShortcutsDialog::None => "Choose app".to_string(),
            ShortcutsDialog::ApplyConfirm { .. } => "Apply shortcuts".to_string(),
        }
    }

    pub fn picker_intent_definition(&self) -> Option<AppIntentDefinition> {
        match &self.dialog {
            ShortcutsDialog::CandidatePicker { intent } => {
                APP_INTENTS.iter().copied().find(|item| item.id == *intent)
            }
            ShortcutsDialog::ApplyConfirm { .. } | ShortcutsDialog::None => None,
        }
    }

    pub fn picker_is_loading(&self) -> bool {
        self.refresh_in_progress && self.discovered_apps.is_empty()
    }

    pub fn picker_has_valid_empty_result(&self) -> bool {
        !self.refresh_in_progress && self.last_refresh.is_some()
    }

    fn handle_main_key(&mut self, code: KeyCode) -> Option<String> {
        match code {
            KeyCode::Down | KeyCode::Char('j') => {
                self.next_intent();
                None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.prev_intent();
                None
            }
            KeyCode::Char('a') => Some(self.open_apply_confirmation()),
            KeyCode::Char('r') => Some(self.refresh()),
            KeyCode::Enter => Some(self.open_picker()),
            _ => None,
        }
    }

    fn handle_picker_key(&mut self, code: KeyCode) -> Option<String> {
        match code {
            KeyCode::Esc => Some(self.cancel_picker()),
            KeyCode::Enter => Some(self.confirm_picker()),
            KeyCode::Down | KeyCode::Char('j') => {
                self.next_picker_candidate();
                None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.prev_picker_candidate();
                None
            }
            KeyCode::Backspace => {
                self.picker_filter.pop();
                self.clamp_picker_selection();
                self.picker_message = None;
                None
            }
            KeyCode::Char(c) if !c.is_control() => {
                self.picker_filter.push(c);
                self.clamp_picker_selection();
                self.picker_message = None;
                None
            }
            _ => None,
        }
    }

    fn handle_apply_key(&mut self, code: KeyCode) -> Option<String> {
        match code {
            KeyCode::Esc => Some(self.cancel_apply()),
            KeyCode::Enter => Some(self.confirm_apply()),
            _ => None,
        }
    }

    fn next_intent(&mut self) {
        let len = APP_INTENTS.len();
        if len > 0 {
            self.selected_intent = (self.selected_intent + 1) % len;
        }
    }

    fn prev_intent(&mut self) {
        let len = APP_INTENTS.len();
        if len > 0 {
            self.selected_intent = if self.selected_intent == 0 {
                len - 1
            } else {
                self.selected_intent - 1
            };
        }
    }

    fn open_picker(&mut self) -> String {
        if self.discovered_apps.is_empty()
            && self.last_refresh.is_none()
            && !self.refresh_in_progress
        {
            self.refresh();
        }

        let intent = self.selected_intent_definition();
        self.dialog = ShortcutsDialog::CandidatePicker { intent: intent.id };
        self.picker_filter.clear();
        self.picker_selected = 0;
        self.picker_message = None;

        let count = self.picker_candidates().len();
        if self.picker_is_loading() {
            self.picker_message = Some(
                "Loading available apps. The picker will update as discovery finishes.".to_string(),
            );
        } else if count == 0 {
            self.picker_message = Some(
                "No matching apps are available yet. Refresh discovery or adjust the filter."
                    .to_string(),
            );
        }

        self.status = format!(
            "{}",
            if self.picker_is_loading() {
                format!(
                    "Loading app candidates for {}. No app is selected automatically.",
                    intent.label
                )
            } else {
                format!(
                    "Choosing a preferred app for {}. No app is selected automatically.",
                    intent.label
                )
            }
        );
        self.status.clone()
    }

    fn open_apply_confirmation(&mut self) -> String {
        self.refresh_wayfire_preview();
        if let Some((intent, status)) = self.first_blocking_preview_status() {
            self.status = format!(
                "Cannot apply shortcuts yet. {} is blocked: {}.",
                self.intent_label(intent),
                status.label()
            );
            return self.status.clone();
        }

        self.dialog = ShortcutsDialog::ApplyConfirm {
            expected_statuses: self.current_preview_statuses(),
        };
        self.status =
            "Review AIOS-managed Wayfire bindings. Enter writes them; Esc cancels.".to_string();
        self.status.clone()
    }

    fn cancel_picker(&mut self) -> String {
        let label = self
            .picker_intent_definition()
            .map(|intent| intent.label)
            .unwrap_or("this role");
        self.dialog = ShortcutsDialog::None;
        self.picker_filter.clear();
        self.picker_selected = 0;
        self.picker_message = None;
        self.status = format!("No changes made for {label}.");
        self.status.clone()
    }

    fn cancel_apply(&mut self) -> String {
        self.dialog = ShortcutsDialog::None;
        self.status = "No Wayfire shortcut changes made.".to_string();
        self.status.clone()
    }

    fn confirm_apply(&mut self) -> String {
        let ShortcutsDialog::ApplyConfirm { expected_statuses } = self.dialog.clone() else {
            self.status = "No apply confirmation is open.".to_string();
            return self.status.clone();
        };

        match self
            .wayfire_service
            .apply(&self.preferences, &expected_statuses)
        {
            Ok(result) => {
                self.refresh_wayfire_preview();
                self.dialog = ShortcutsDialog::None;
                self.status = apply_success_status(&result);
                self.status.clone()
            }
            Err(err) => {
                self.refresh_wayfire_preview();
                self.dialog = ShortcutsDialog::None;
                self.status = apply_error_status(&err);
                self.status.clone()
            }
        }
    }

    fn confirm_picker(&mut self) -> String {
        let Some(intent) = self.picker_intent_definition() else {
            self.dialog = ShortcutsDialog::None;
            self.status = "No shortcut role is selected.".to_string();
            return self.status.clone();
        };

        let candidates = self.picker_candidates();
        let Some(candidate) = candidates.get(self.picker_selected).cloned() else {
            self.picker_message = Some("Choose an app before saving.".to_string());
            self.status = format!("No app chosen yet for {}.", intent.label);
            return self.status.clone();
        };

        match self
            .prefs_service
            .save_preferred_app(intent.id, &candidate.desktop_path)
        {
            Ok(()) => {
                self.preferences.insert(
                    intent.id,
                    PreferredIntentApp {
                        desktop_path: candidate.desktop_path.clone(),
                    },
                );
                self.refresh_wayfire_preview();
                self.dialog = ShortcutsDialog::None;
                self.picker_filter.clear();
                self.picker_selected = 0;
                self.picker_message = None;
                self.status = format!("{} now uses {} by default.", intent.label, candidate.name);
                self.status.clone()
            }
            Err(err) => {
                self.picker_message = Some(format!("Could not save the preferred app. {err}"));
                self.status = format!("Could not save {} yet.", intent.label);
                self.status.clone()
            }
        }
    }

    fn next_picker_candidate(&mut self) {
        let len = self.picker_candidates().len();
        if len > 0 {
            self.picker_selected = (self.picker_selected + 1) % len;
        }
    }

    fn prev_picker_candidate(&mut self) {
        let len = self.picker_candidates().len();
        if len > 0 {
            self.picker_selected = if self.picker_selected == 0 {
                len - 1
            } else {
                self.picker_selected - 1
            };
        }
    }

    fn clamp_picker_selection(&mut self) {
        let len = self.picker_candidates().len();
        if len == 0 {
            self.picker_selected = 0;
        } else if self.picker_selected >= len {
            self.picker_selected = len - 1;
        }
    }

    fn reload_preferences(&mut self) -> Result<(), String> {
        let prefs = self.prefs_service.load()?;
        self.preferences = prefs.intents;
        Ok(())
    }

    fn refresh_wayfire_preview(&mut self) {
        let preview = self.wayfire_service.preview(&self.preferences);
        self.wayfire_preview = preview.previews;
    }

    fn refresh(&mut self) -> String {
        if self.refresh_in_progress {
            self.status = "App shortcut discovery is already running.".to_string();
            return self.status.clone();
        }

        let (tx, rx) = mpsc::channel();
        self.discovery_task = Some(rx);
        self.refresh_in_progress = true;
        self.status = "Loading app candidates for shortcut roles...".to_string();
        thread::spawn(move || {
            let start = Instant::now();
            let (apps, stats) = discover_system_apps(&Default::default(), &Default::default());
            let _ = tx.send(ShortcutsDiscoveryResult {
                apps,
                stats,
                elapsed_ms: start.elapsed().as_millis(),
            });
        });
        self.status.clone()
    }

    fn candidates_for_intent(&self, intent: AppIntentId) -> Vec<RankedCandidate> {
        let mut candidates = self
            .discovered_apps
            .iter()
            .filter_map(|app| {
                let source = match app.source {
                    DiscoveredSource::SystemPackage => IntentCandidateSource::SystemPackage,
                    DiscoveredSource::Flatpak
                    | DiscoveredSource::AppImage
                    | DiscoveredSource::LocalDesktop => IntentCandidateSource::UnknownExternal,
                };
                match_intent_candidate(
                    intent,
                    &app.name,
                    app.exec.as_deref(),
                    &app.desktop_path,
                    source,
                )
                .map(|matched| candidate_from_app(app, matched))
            })
            .collect::<Vec<_>>();

        candidates.sort_by(|left, right| {
            right
                .score
                .cmp(&left.score)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
        });
        candidates
    }

    fn preferred_label(&self, intent: AppIntentId) -> (String, bool) {
        let Some(preferred) = self.preferences.get(&intent) else {
            return ("Not configured".to_string(), false);
        };

        if !preferred.desktop_path.exists() {
            return ("Missing".to_string(), true);
        }

        let label = self
            .discovered_apps
            .iter()
            .find(|app| app.desktop_path == preferred.desktop_path)
            .map(|app| app.name.clone())
            .unwrap_or_else(|| desktop_stem_label(&preferred.desktop_path));
        (label, false)
    }

    fn intent_label(&self, intent: AppIntentId) -> &'static str {
        APP_INTENTS
            .iter()
            .find(|definition| definition.id == intent)
            .map(|definition| definition.label)
            .unwrap_or("Shortcut role")
    }

    fn binding_status(&self, intent: AppIntentId) -> (String, bool) {
        self.wayfire_preview
            .get(&intent)
            .map(|preview| {
                let status = &preview.status;
                (status.label(), status.is_warning())
            })
            .unwrap_or_else(|| {
                (
                    WayfirePreviewStatus::UnsupportedConfigState {
                        reason: "Preview unavailable".to_string(),
                    }
                    .label(),
                    true,
                )
            })
    }

    fn current_preview_statuses(&self) -> BTreeMap<AppIntentId, WayfirePreviewStatus> {
        self.wayfire_preview
            .iter()
            .map(|(intent, preview)| (*intent, preview.status.clone()))
            .collect()
    }

    fn first_blocking_preview_status(&self) -> Option<(AppIntentId, WayfirePreviewStatus)> {
        self.wayfire_preview
            .iter()
            .find_map(|(intent, preview)| match preview.status {
                WayfirePreviewStatus::Ready | WayfirePreviewStatus::AlreadyManaged => None,
                _ => Some((*intent, preview.status.clone())),
            })
    }

    pub fn planned_binding_lines(&self) -> Vec<String> {
        APP_INTENTS
            .iter()
            .filter_map(|intent| {
                self.wayfire_preview.get(&intent.id).map(|preview| {
                    format!(
                        "{} -> {}",
                        preview.binding_value.replace("<super> KEY_", "Super+"),
                        intent.label
                    )
                })
            })
            .collect()
    }
}

fn apply_success_status(result: &WayfireApplyResult) -> String {
    format!(
        "Applied {} AIOS shortcut entries. Backup: {}. Restart Wayfire or log out/in for shortcuts to take effect.",
        result.written_count(),
        result.backup_path.display()
    )
}

fn apply_error_status(err: &WayfireApplyError) -> String {
    format!("Wayfire shortcuts were not applied. {err}")
}

fn candidate_from_app(app: &DiscoveredApp, matched: IntentCandidateMatch) -> RankedCandidate {
    RankedCandidate {
        name: app.name.clone(),
        desktop_path: app.desktop_path.clone(),
        score: matched.score,
        reason: matched.reason,
        confidence: matched.confidence_label(),
        identity_label: candidate_identity_label(app),
    }
}

fn desktop_stem_label(path: &std::path::Path) -> String {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .map(|label| label.replace(['.', '_'], " "))
        .unwrap_or_else(|| path.display().to_string())
}

fn candidate_identity_label(app: &DiscoveredApp) -> String {
    let stem = app
        .desktop_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("unknown.desktop");
    format!("{} • {}", source_channel_label(app.source), stem)
}

fn source_channel_label(source: DiscoveredSource) -> &'static str {
    match source {
        DiscoveredSource::SystemPackage => "system package",
        DiscoveredSource::Flatpak => "flatpak",
        DiscoveredSource::AppImage => "appimage",
        DiscoveredSource::LocalDesktop => "local desktop app",
    }
}
