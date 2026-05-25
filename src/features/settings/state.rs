use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use crate::app::append_debug_log;
use crate::hub::events::SettingsEvent;
use crate::services::bluetooth::{
    BluetoothDevice, BluetoothService, BluetoothServiceError, BluetoothState,
};
use crate::services::power::{
    BatteryChargeThresholds, BatteryHealthInfo, BatteryState, PowerCapabilities, PowerProfile,
    PowerProfileOption, PowerService, PowerServiceError, PowerState,
};
use crate::services::time_region::{TimeRegionError, TimeRegionService, TimeRegionState};
use aios_display_tool::{
    model::{DisplayConfig, DisplayInfo as ManagedDisplay, DisplayState},
    service::DisplayService,
};
use aios_net::network::{Network, WifiService};
use chrono::Local;
use crossterm::event::KeyCode;

const POWER_LIVE_REFRESH_DEBOUNCE: Duration = Duration::from_millis(750);
const BLUETOOTH_LIVE_REFRESH_DEBOUNCE: Duration = Duration::from_millis(750);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    About,
    Updates,
    RestoreBackup,
    Recovery,
    LogsDiagnostics,
    Ai,
    Search,
    Automations,
    PrivacyAiPermissions,
    Themes,
    Appearance,
    LockScreen,
    Notifications,
    Sound,
    WiFi,
    Bluetooth,
    Display,
    Power,
    InputDevices,
    ClockAlarms,
    CalendarIntegrations,
    Todos,
    LanguageRegion,
    Installer,
    DefaultApps,
    StartupApps,
    Accounts,
    Security,
}

impl SettingsCategory {
    pub const ALL: [Self; 28] = [
        Self::About,
        Self::Updates,
        Self::RestoreBackup,
        Self::Recovery,
        Self::LogsDiagnostics,
        Self::Ai,
        Self::Search,
        Self::Automations,
        Self::PrivacyAiPermissions,
        Self::Themes,
        Self::Appearance,
        Self::LockScreen,
        Self::Notifications,
        Self::Sound,
        Self::WiFi,
        Self::Bluetooth,
        Self::Display,
        Self::Power,
        Self::InputDevices,
        Self::ClockAlarms,
        Self::CalendarIntegrations,
        Self::Todos,
        Self::LanguageRegion,
        Self::Installer,
        Self::DefaultApps,
        Self::StartupApps,
        Self::Accounts,
        Self::Security,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::About => "About",
            Self::Updates => "Updates",
            Self::RestoreBackup => "Restore / Backup",
            Self::Recovery => "Recovery",
            Self::LogsDiagnostics => "Logs / Diagnostics",
            Self::Ai => "AI",
            Self::Search => "Search",
            Self::Automations => "Automations",
            Self::PrivacyAiPermissions => "Privacy / AI permissions",
            Self::Themes => "Themes",
            Self::Appearance => "Appearance",
            Self::LockScreen => "Lock Screen",
            Self::Notifications => "Notifications",
            Self::Sound => "Sound",
            Self::WiFi => "WiFi",
            Self::Bluetooth => "Bluetooth",
            Self::Display => "Display",
            Self::Power => "Power",
            Self::InputDevices => "Input Devices",
            Self::ClockAlarms => "Clock / Alarms",
            Self::CalendarIntegrations => "Calendar Integrations",
            Self::Todos => "Todos",
            Self::LanguageRegion => "Language / Region",
            Self::Installer => "Installer",
            Self::DefaultApps => "Default Apps",
            Self::StartupApps => "Startup Apps",
            Self::Accounts => "Accounts",
            Self::Security => "Security",
        }
    }

    pub fn section(self) -> &'static str {
        match self {
            Self::About
            | Self::Updates
            | Self::RestoreBackup
            | Self::Recovery
            | Self::LogsDiagnostics => "Identity / System",
            Self::Ai | Self::Search | Self::Automations | Self::PrivacyAiPermissions => {
                "Intelligence"
            }
            Self::Themes
            | Self::Appearance
            | Self::LockScreen
            | Self::Notifications
            | Self::Sound => "Personalization",
            Self::WiFi | Self::Bluetooth | Self::Display | Self::Power | Self::InputDevices => {
                "Hardware"
            }
            Self::ClockAlarms | Self::CalendarIntegrations | Self::Todos | Self::LanguageRegion => {
                "Productivity"
            }
            Self::Installer
            | Self::DefaultApps
            | Self::StartupApps
            | Self::Accounts
            | Self::Security => "System Behavior",
        }
    }

    pub fn available(self) -> bool {
        matches!(
            self,
            Self::About
                | Self::WiFi
                | Self::Bluetooth
                | Self::Display
                | Self::Power
                | Self::ClockAlarms
                | Self::LanguageRegion
        )
    }

    fn next(self) -> Self {
        let all = Self::ALL;
        let idx = all.iter().position(|item| *item == self).unwrap_or(0);
        all[(idx + 1) % all.len()]
    }

    fn prev(self) -> Self {
        let all = Self::ALL;
        let idx = all.iter().position(|item| *item == self).unwrap_or(0);
        all[(idx + all.len() - 1) % all.len()]
    }
}

#[derive(Debug, Clone, Default)]
pub struct AboutInfo {
    pub hostname: String,
    pub machine_model: String,
    pub cpu: String,
    pub ram: String,
    pub storage: String,
    pub gpu: String,
    pub kernel: String,
    pub distro_session: String,
    pub uptime: String,
    pub battery: String,
    pub network: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPaneFocus {
    Categories,
    Detail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiMode {
    Browse,
    PasswordPrompt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayMode {
    Browse,
    PreviewActive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayDialog {
    None,
    ResolutionPicker { selected: usize },
    RefreshPicker { selected: usize },
    ScalePicker { selected: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerDialog {
    None,
    ThresholdPasswordPrompt,
    ThresholdValuePicker {
        field: PowerThresholdField,
        selected: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageRegionDialog {
    None,
    TimezonePicker { selected: usize },
    TimezonePasswordPrompt,
    TimeSyncPasswordPrompt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageRegionRow {
    Timezone,
    Locale,
    Keyboard,
    TimeSync,
}

impl LanguageRegionRow {
    const ALL: [Self; 4] = [Self::Timezone, Self::Locale, Self::Keyboard, Self::TimeSync];

    fn from_index(index: usize) -> Self {
        Self::ALL[index.min(Self::ALL.len().saturating_sub(1))]
    }

    fn label(self) -> &'static str {
        match self {
            Self::Timezone => "Time zone",
            Self::Locale => "Locale",
            Self::Keyboard => "Keyboard",
            Self::TimeSync => "Time sync",
        }
    }
}

#[derive(Debug)]
struct LiveRefreshTask<T> {
    pending: bool,
    last_event_at: Option<Instant>,
    in_progress: bool,
    rx: Option<Receiver<T>>,
}

#[derive(Debug)]
enum LiveRefreshPoll<T> {
    Ready(T),
    Empty,
    Disconnected,
}

impl<T> Default for LiveRefreshTask<T> {
    fn default() -> Self {
        Self {
            pending: false,
            last_event_at: None,
            in_progress: false,
            rx: None,
        }
    }
}

impl<T> LiveRefreshTask<T> {
    fn mark_pending(&mut self) {
        self.pending = true;
        self.last_event_at = Some(Instant::now());
    }

    fn clear_pending(&mut self) {
        self.pending = false;
        self.last_event_at = None;
    }

    fn clear(&mut self) {
        self.pending = false;
        self.last_event_at = None;
        self.in_progress = false;
        self.rx = None;
    }

    fn should_start(&self, debounce: Duration) -> bool {
        self.pending
            && !self.in_progress
            && self
                .last_event_at
                .is_some_and(|last| last.elapsed() >= debounce)
    }

    fn start(&mut self, rx: Receiver<T>) {
        self.rx = Some(rx);
        self.in_progress = true;
        self.pending = false;
    }

    fn finish(&mut self) {
        self.in_progress = false;
    }

    fn pending(&self) -> bool {
        self.pending
    }

    fn poll(&mut self) -> Option<LiveRefreshPoll<T>> {
        let rx = self.rx.take()?;
        match rx.try_recv() {
            Ok(value) => Some(LiveRefreshPoll::Ready(value)),
            Err(TryRecvError::Empty) => {
                self.rx = Some(rx);
                Some(LiveRefreshPoll::Empty)
            }
            Err(TryRecvError::Disconnected) => Some(LiveRefreshPoll::Disconnected),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BluetoothRow {
    AdapterPower,
    Discoverable,
    Pairable,
    Scanning,
    PairedDeviceConnect(usize),
    PairedDeviceTrust(usize),
    NearbyDevicePair(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum BluetoothSelectionKey {
    Adapter(usize),
    PairedDevice {
        object_path: String,
        trust_row: bool,
    },
    NearbyDevice {
        object_path: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BluetoothTab {
    Devices,
    More,
}

impl BluetoothTab {
    pub const ALL: [Self; 2] = [Self::Devices, Self::More];

    pub fn label(self) -> &'static str {
        match self {
            Self::Devices => "Devices",
            Self::More => "More",
        }
    }

    fn next(self) -> Self {
        let index = Self::ALL.iter().position(|item| *item == self).unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    fn prev(self) -> Self {
        let index = Self::ALL.iter().position(|item| *item == self).unwrap_or(0);
        Self::ALL[(index + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BluetoothFocus {
    Tabs,
    Content,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PowerRow {
    Profile(usize),
    BatteryProtection,
    ResumeBelow,
    MaxCharge,
    ApplyBatteryCare,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerThresholdField {
    ResumeBelow,
    MaxCharge,
}

const FULL_CHARGE_SENTINEL: (u8, u8) = (255, 255);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolutionChoice {
    pub width: u32,
    pub height: u32,
    pub is_current: bool,
    pub is_preferred: bool,
}

#[derive(Debug, Clone)]
pub struct WifiInfo {
    pub service: WifiService,
    pub networks: Vec<Network>,
    pub selected_network: usize,
    pub mode: WifiMode,
    pub target_network: Option<Network>,
    pub password_buffer: String,
    pub last_scan: Option<Instant>,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct DisplayInfo {
    pub service: DisplayService,
    pub detected: Option<DisplayState>,
    pub baseline: Vec<DisplayConfig>,
    pub pending: Vec<DisplayConfig>,
    pub original_runtime: Option<Vec<DisplayConfig>>,
    pub selected_display: usize,
    pub mode: DisplayMode,
    pub dialog: DisplayDialog,
    pub last_refresh: Option<Instant>,
    pub status: String,
    pub config_path: PathBuf,
}

#[derive(Debug)]
pub struct PowerInfo {
    pub service: PowerService,
    pub state: Option<PowerState>,
    pub selected_profile: usize,
    pub selected_row: usize,
    pub dialog: PowerDialog,
    pub password_buffer: String,
    pub staged_threshold_enabled: Option<bool>,
    pub staged_start_percent: Option<u8>,
    pub staged_end_percent: Option<u8>,
    pending_thresholds: Option<(u8, u8)>,
    live_refresh: LiveRefreshTask<Result<PowerState, PowerServiceError>>,
    pub last_refresh: Option<Instant>,
    pub status: String,
}

#[derive(Debug)]
pub struct BluetoothInfo {
    pub service: BluetoothService,
    pub state: BluetoothState,
    pub active_tab: BluetoothTab,
    pub focus: BluetoothFocus,
    pub selected_row: usize,
    pub last_refresh: Option<Instant>,
    pub last_scan_poll: Option<Instant>,
    pub scan_session: BluetoothScanSession,
    live_refresh: LiveRefreshTask<Result<BluetoothState, BluetoothServiceError>>,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct LanguageRegionInfo {
    pub service: TimeRegionService,
    pub state: TimeRegionState,
    pub selected_row: usize,
    pub dialog: LanguageRegionDialog,
    pub timezone_choices: Vec<String>,
    pub timezone_filter: String,
    pub pending_timezone: Option<String>,
    pub pending_ntp_enabled: Option<bool>,
    pub modal_origin_row: Option<usize>,
    pub password_buffer: String,
    pub timezone_modal_message: Option<String>,
    pub ntp_modal_message: Option<String>,
    pub last_refresh: Option<Instant>,
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct ClockAlarmsInfo {
    pub service: TimeRegionService,
    pub context: TimeRegionState,
    pub current_local_time: String,
    pub last_tick: Option<Instant>,
    pub last_refresh: Option<Instant>,
    pub status: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BluetoothScanSession {
    Idle,
    Running {
        started_at: Instant,
        timeout_at: Instant,
    },
}

impl BluetoothScanSession {
    fn running_now() -> Self {
        let started_at = Instant::now();
        Self::Running {
            started_at,
            timeout_at: started_at + std::time::Duration::from_secs(18),
        }
    }

    fn is_active(self) -> bool {
        matches!(self, Self::Running { timeout_at, .. } if Instant::now() < timeout_at)
    }

    fn timed_out(self) -> bool {
        matches!(self, Self::Running { timeout_at, .. } if Instant::now() >= timeout_at)
    }

    fn remaining_seconds(self) -> Option<u64> {
        match self {
            Self::Running { timeout_at, .. } if Instant::now() < timeout_at => Some(
                timeout_at
                    .saturating_duration_since(Instant::now())
                    .as_secs(),
            ),
            _ => None,
        }
    }
}

impl Default for WifiInfo {
    fn default() -> Self {
        Self {
            service: WifiService::new(),
            networks: Vec::new(),
            selected_network: 0,
            mode: WifiMode::Browse,
            target_network: None,
            password_buffer: String::new(),
            last_scan: None,
            status: "Press Enter or r to scan for WiFi networks.".to_string(),
        }
    }
}

impl Default for DisplayInfo {
    fn default() -> Self {
        Self {
            service: DisplayService::new(),
            detected: None,
            baseline: Vec::new(),
            pending: Vec::new(),
            original_runtime: None,
            selected_display: 0,
            mode: DisplayMode::Browse,
            dialog: DisplayDialog::None,
            last_refresh: None,
            status: "Press Enter or r to load connected displays.".to_string(),
            config_path: default_wayfire_config_path(),
        }
    }
}

impl Default for PowerInfo {
    fn default() -> Self {
        Self {
            service: PowerService::new(),
            state: None,
            selected_profile: 0,
            selected_row: 0,
            dialog: PowerDialog::None,
            password_buffer: String::new(),
            staged_threshold_enabled: None,
            staged_start_percent: None,
            staged_end_percent: None,
            pending_thresholds: None,
            live_refresh: LiveRefreshTask::default(),
            last_refresh: None,
            status: "Press right or r to load battery and power information.".to_string(),
        }
    }
}

impl Default for BluetoothInfo {
    fn default() -> Self {
        Self {
            service: BluetoothService::new(),
            state: BluetoothState::default(),
            active_tab: BluetoothTab::Devices,
            focus: BluetoothFocus::Tabs,
            selected_row: 0,
            last_refresh: None,
            last_scan_poll: None,
            scan_session: BluetoothScanSession::Idle,
            live_refresh: LiveRefreshTask::default(),
            status: "Press right or r to load Bluetooth status.".to_string(),
        }
    }
}

impl Default for LanguageRegionInfo {
    fn default() -> Self {
        Self {
            service: TimeRegionService::new(),
            state: TimeRegionState::default(),
            selected_row: 0,
            dialog: LanguageRegionDialog::None,
            timezone_choices: Vec::new(),
            timezone_filter: String::new(),
            pending_timezone: None,
            pending_ntp_enabled: None,
            modal_origin_row: None,
            password_buffer: String::new(),
            timezone_modal_message: None,
            ntp_modal_message: None,
            last_refresh: None,
            status: "Press right or r to load language and region information.".to_string(),
        }
    }
}

impl Default for ClockAlarmsInfo {
    fn default() -> Self {
        Self {
            service: TimeRegionService::new(),
            context: TimeRegionState::default(),
            current_local_time: format_local_clock(),
            last_tick: None,
            last_refresh: None,
            status: "Press right or r to load clock context.".to_string(),
        }
    }
}

#[derive(Debug)]
pub struct SettingsState {
    pub selected_category: SettingsCategory,
    pub pane_focus: SettingsPaneFocus,
    pub about: AboutInfo,
    pub wifi: WifiInfo,
    pub bluetooth: BluetoothInfo,
    pub display: DisplayInfo,
    pub power: PowerInfo,
    pub clock_alarms: ClockAlarmsInfo,
    pub language_region: LanguageRegionInfo,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            selected_category: SettingsCategory::About,
            pane_focus: SettingsPaneFocus::Categories,
            about: AboutInfo::default(),
            wifi: WifiInfo::default(),
            bluetooth: BluetoothInfo::default(),
            display: DisplayInfo::default(),
            power: PowerInfo::default(),
            clock_alarms: ClockAlarmsInfo::default(),
            language_region: LanguageRegionInfo::default(),
        }
    }
}

impl ClockAlarmsInfo {
    pub fn refresh(&mut self) -> String {
        self.context = self.service.read_state();
        self.current_local_time = format_local_clock();
        let now = Instant::now();
        self.last_tick = Some(now);
        self.last_refresh = Some(now);
        self.set_status("Clock context refreshed.".to_string());
        self.status.clone()
    }

    pub fn tick(&mut self) {
        let should_tick = self
            .last_tick
            .map(|last_tick| last_tick.elapsed() >= Duration::from_secs(1))
            .unwrap_or(true);
        if should_tick {
            self.current_local_time = format_local_clock();
            self.last_tick = Some(Instant::now());
        }
    }

    pub fn set_status(&mut self, status: String) {
        self.status = status;
    }

    pub fn timezone_label(&self) -> String {
        self.context
            .timedate
            .timezone
            .clone()
            .unwrap_or_else(|| "unknown timezone".to_string())
    }

    pub fn clock_sync_label(&self) -> String {
        self.context
            .timedate
            .system_clock_synchronized
            .clone()
            .unwrap_or_else(|| "unknown".to_string())
    }

    pub fn ntp_label(&self) -> String {
        self.context
            .timedate
            .ntp_service
            .clone()
            .unwrap_or_else(|| "unknown".to_string())
    }

    pub fn last_refresh_label(&self) -> String {
        match self.last_refresh {
            Some(last_refresh) => format!("{}s ago", last_refresh.elapsed().as_secs()),
            None => "never".to_string(),
        }
    }
}

fn format_local_clock() -> String {
    Local::now().format("%A, %Y-%m-%d %H:%M:%S").to_string()
}

impl SettingsState {
    pub fn enter_module(&mut self) {
        self.selected_category = SettingsCategory::About;
        self.pane_focus = SettingsPaneFocus::Categories;
        self.refresh_active();
    }

    pub fn enter_category(&mut self, category: SettingsCategory) -> String {
        self.selected_category = category;
        self.pane_focus = SettingsPaneFocus::Categories;
        self.refresh_active()
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Option<String> {
        match self.selected_category {
            SettingsCategory::WiFi => {
                if self.handle_wifi_key(code).is_some() {
                    return None;
                }
            }
            SettingsCategory::Bluetooth => {
                if self.handle_bluetooth_key(code).is_some() {
                    return None;
                }
            }
            SettingsCategory::Display => {
                if self.handle_display_key(code).is_some() {
                    return None;
                }
            }
            SettingsCategory::Power => {
                if self.handle_power_key(code).is_some() {
                    return None;
                }
            }
            SettingsCategory::ClockAlarms => {
                if self.handle_clock_alarms_key(code).is_some() {
                    return None;
                }
            }
            SettingsCategory::LanguageRegion => {
                if self.handle_language_region_key(code).is_some() {
                    return None;
                }
            }
            _ => {}
        }

        match code {
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Enter => {
                Some(self.enter_selected_detail())
            }
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => {
                self.pane_focus = SettingsPaneFocus::Categories;
                None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.pane_focus == SettingsPaneFocus::Categories {
                    self.selected_category = self.selected_category.next();
                }
                None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.pane_focus == SettingsPaneFocus::Categories {
                    self.selected_category = self.selected_category.prev();
                }
                None
            }
            KeyCode::Char('r') => {
                if self.selected_category == SettingsCategory::WiFi {
                    self.refresh_active();
                    None
                } else {
                    Some(self.refresh_active())
                }
            }
            _ => None,
        }
    }

    pub fn tick(&mut self) -> Option<String> {
        if self.selected_category == SettingsCategory::Bluetooth {
            self.bluetooth.tick();
            return self.bluetooth.tick_live_refresh();
        }
        if self.selected_category == SettingsCategory::Power {
            return self.power.tick_live_refresh();
        }
        if self.selected_category == SettingsCategory::ClockAlarms {
            self.clock_alarms.tick();
            return None;
        }
        None
    }

    pub fn handle_event(&mut self, event: SettingsEvent) -> Option<String> {
        if event == SettingsEvent::PowerChanged {
            let status = "Power changed; refreshing...".to_string();
            self.power.live_refresh.mark_pending();
            self.power.set_status(status.clone());
            return (self.selected_category == SettingsCategory::Power).then_some(status);
        }

        if event == SettingsEvent::BluetoothChanged {
            let status = if self.bluetooth.effective_scanning_active() {
                self.bluetooth.live_refresh.clear_pending();
                "Bluetooth changed during scan; scan refresh will update this page.".to_string()
            } else if self.selected_category == SettingsCategory::Bluetooth {
                self.bluetooth.live_refresh.mark_pending();
                "Bluetooth changed; refreshing...".to_string()
            } else {
                "Bluetooth changed. Press r to refresh.".to_string()
            };
            self.bluetooth.set_status(status.clone());
            append_debug_log(&format!(
                "[bluetooth-watch] SettingsState handled BluetoothChanged active={}",
                self.selected_category == SettingsCategory::Bluetooth
            ));
            return (self.selected_category == SettingsCategory::Bluetooth).then_some(status);
        }

        let category = match event {
            SettingsEvent::WifiChanged => SettingsCategory::WiFi,
            SettingsEvent::TimeRegionChanged => SettingsCategory::LanguageRegion,
            SettingsEvent::DisplayChanged => SettingsCategory::Display,
            SettingsEvent::PowerChanged => SettingsCategory::Power,
            SettingsEvent::BluetoothChanged => SettingsCategory::Bluetooth,
        };

        if self.selected_category == category {
            Some(format!(
                "{} reported a live change. Press r to force resync.",
                category.label()
            ))
        } else {
            None
        }
    }

    pub fn footer_hint(&self) -> &'static str {
        match self.selected_category {
            SettingsCategory::WiFi => match self.wifi.mode {
                WifiMode::PasswordPrompt => {
                    "WiFi: type password   Enter = connect   Backspace = delete   Esc = cancel"
                }
                WifiMode::Browse if self.pane_focus == SettingsPaneFocus::Detail => {
                    "WiFi: ↑↓ = networks   Enter = connect   x = disconnect   f = forget   r = rescan   h/Esc = categories"
                }
                _ => {
                    "Settings: ↑↓ = categories   →/Enter = open selected   r = refresh   Esc = hub"
                }
            },
            SettingsCategory::Bluetooth if self.pane_focus == SettingsPaneFocus::Detail => {
                match self.bluetooth.focus {
                    BluetoothFocus::Tabs => {
                        "Bluetooth tabs: ←/→ = switch views   ↓/Enter = open rows   Tab/Shift+Tab = alt   Esc = sections"
                    }
                    BluetoothFocus::Content => {
                        "Bluetooth: ↑↓ = move   Enter = act   t = toggle rows   ← = tabs   Esc = sections   r = refresh"
                    }
                }
            }
            SettingsCategory::Bluetooth => {
                "Settings: ↑↓ = sections   →/Enter = open Bluetooth   r = refresh   Esc = hub"
            }
            SettingsCategory::Display => match self.display.mode {
                DisplayMode::PreviewActive => {
                    "Display preview live: A = accept and persist   V/Esc = revert   ↑↓ = displays"
                }
                DisplayMode::Browse
                    if self.display.dialog != DisplayDialog::None
                        && self.pane_focus == SettingsPaneFocus::Detail =>
                {
                    "Display picker: ↑↓ = choose   Enter = select   Esc = cancel"
                }
                DisplayMode::Browse if self.pane_focus == SettingsPaneFocus::Detail => {
                    "Display: ↑↓ = displays   R/F/S = open picker   E = enable   Enter = preview   A = accept   V = revert"
                }
                _ => {
                    "Settings: ↑↓ = categories   →/Enter = open selected   r = refresh   Esc = hub"
                }
            },
            SettingsCategory::Power if self.pane_focus == SettingsPaneFocus::Detail => {
                match self.power.dialog {
                    PowerDialog::ThresholdPasswordPrompt => {
                        "Battery Care: type password   Enter = apply   Backspace = delete   Esc = cancel"
                    }
                    PowerDialog::ThresholdValuePicker { .. } => {
                        "Battery Care picker: ↑↓ = choose   Enter = select   Esc = cancel"
                    }
                    PowerDialog::None => {
                        "Power: ↑↓ = move   Enter = open/apply   Space = toggle protection   A = apply   r = refresh"
                    }
                }
            }
            SettingsCategory::Power => {
                "Settings: ↑↓ = sections   →/Enter = open Power   r = refresh   Esc = hub"
            }
            SettingsCategory::ClockAlarms if self.pane_focus == SettingsPaneFocus::Detail => {
                "Clock / Alarms: clock updates live   r = refresh context   ←/Esc = sections"
            }
            SettingsCategory::ClockAlarms => {
                "Settings: ↑↓ = sections   →/Enter = open Clock / Alarms   r = refresh   Esc = hub"
            }
            SettingsCategory::LanguageRegion if self.pane_focus == SettingsPaneFocus::Detail => {
                match self.language_region.dialog {
                    LanguageRegionDialog::TimezonePicker { .. } => {
                        "Timezone picker: type to filter   ↑↓ = choose   Enter = set   Backspace = edit   Esc = cancel"
                    }
                    LanguageRegionDialog::TimezonePasswordPrompt => {
                        "Timezone: type password   Enter = apply   Backspace = delete   Esc = cancel"
                    }
                    LanguageRegionDialog::TimeSyncPasswordPrompt => {
                        "Time sync: type password   Enter = apply   Backspace = delete   Esc = cancel"
                    }
                    LanguageRegionDialog::None => {
                        "Language / Region: ↑↓ = rows   Enter = edit timezone   t = toggle time sync   r = refresh"
                    }
                }
            }
            SettingsCategory::LanguageRegion => {
                "Settings: ↑↓ = sections   →/Enter = open Language / Region   r = refresh   Esc = hub"
            }
            _ => "Settings: ↑↓ = categories   →/Enter = open selected   r = refresh   Esc = hub",
        }
    }

    pub fn can_leave_module(&self) -> bool {
        match self.selected_category {
            SettingsCategory::WiFi => {
                self.pane_focus == SettingsPaneFocus::Categories
                    && self.wifi.mode == WifiMode::Browse
            }
            SettingsCategory::About => self.pane_focus == SettingsPaneFocus::Categories,
            SettingsCategory::Display => {
                self.pane_focus == SettingsPaneFocus::Categories
                    && self.display.mode == DisplayMode::Browse
                    && self.display.dialog == DisplayDialog::None
            }
            SettingsCategory::Bluetooth => self.pane_focus == SettingsPaneFocus::Categories,
            SettingsCategory::Power => self.pane_focus == SettingsPaneFocus::Categories,
            SettingsCategory::ClockAlarms => self.pane_focus == SettingsPaneFocus::Categories,
            SettingsCategory::LanguageRegion => self.pane_focus == SettingsPaneFocus::Categories,
            _ => true,
        }
    }

    fn enter_selected_detail(&mut self) -> String {
        if self.selected_category.available() {
            self.pane_focus = SettingsPaneFocus::Detail;
            self.refresh_active()
        } else {
            format!(
                "Settings: {} is planned for a later phase.",
                self.selected_category.label()
            )
        }
    }

    fn refresh_active(&mut self) -> String {
        match self.selected_category {
            SettingsCategory::About => {
                self.about = AboutInfo::collect();
                "Settings refreshed machine identity data.".to_string()
            }
            SettingsCategory::WiFi => {
                self.pane_focus = SettingsPaneFocus::Detail;
                self.wifi.scan()
            }
            SettingsCategory::Bluetooth => {
                self.pane_focus = SettingsPaneFocus::Detail;
                self.bluetooth.focus_tabs();
                self.bluetooth.refresh()
            }
            SettingsCategory::Display => {
                self.pane_focus = SettingsPaneFocus::Detail;
                self.display.refresh()
            }
            SettingsCategory::Power => {
                self.pane_focus = SettingsPaneFocus::Detail;
                self.power.refresh()
            }
            SettingsCategory::ClockAlarms => {
                self.pane_focus = SettingsPaneFocus::Detail;
                self.clock_alarms.refresh()
            }
            SettingsCategory::LanguageRegion => {
                self.pane_focus = SettingsPaneFocus::Detail;
                self.language_region.refresh()
            }
            other => format!("Settings: {} is planned for a later phase.", other.label()),
        }
    }

    fn handle_clock_alarms_key(&mut self, code: KeyCode) -> Option<String> {
        if self.pane_focus != SettingsPaneFocus::Detail {
            return None;
        }

        match code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => {
                self.pane_focus = SettingsPaneFocus::Categories;
                self.clock_alarms
                    .set_status("Clock / Alarms focus returned to sections.".to_string());
                Some(String::new())
            }
            KeyCode::Char('r') => Some(self.clock_alarms.refresh()),
            _ => None,
        }
    }

    fn handle_language_region_key(&mut self, code: KeyCode) -> Option<String> {
        if self.pane_focus != SettingsPaneFocus::Detail {
            return None;
        }

        if self.language_region.dialog != LanguageRegionDialog::None {
            return self.handle_language_region_dialog_key(code);
        }

        match code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => {
                self.pane_focus = SettingsPaneFocus::Categories;
                self.language_region
                    .set_status("Language / Region focus returned to sections.".to_string());
                Some(String::new())
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.language_region.next_row();
                None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.language_region.prev_row();
                None
            }
            KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') => {
                Some(self.language_region.activate_selected())
            }
            KeyCode::Char('t') => Some(self.language_region.toggle_time_sync()),
            KeyCode::Char('r') => Some(self.language_region.refresh()),
            _ => None,
        }
    }

    fn handle_language_region_dialog_key(&mut self, code: KeyCode) -> Option<String> {
        match self.language_region.dialog {
            LanguageRegionDialog::TimezonePicker { .. } => match code {
                KeyCode::Esc => Some(self.language_region.cancel_timezone_picker()),
                KeyCode::Enter => Some(self.language_region.confirm_timezone_picker()),
                KeyCode::Down | KeyCode::Char('j') => {
                    self.language_region.next_timezone_choice();
                    None
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.language_region.prev_timezone_choice();
                    None
                }
                KeyCode::Backspace => {
                    self.language_region.pop_timezone_filter();
                    None
                }
                KeyCode::Char(c) => {
                    self.language_region.push_timezone_filter(c);
                    None
                }
                _ => None,
            },
            LanguageRegionDialog::TimezonePasswordPrompt => match code {
                KeyCode::Esc => Some(self.language_region.cancel_timezone_password()),
                KeyCode::Enter => Some(self.language_region.submit_timezone_password()),
                KeyCode::Backspace => {
                    self.language_region.password_buffer.pop();
                    None
                }
                KeyCode::Char(c) => {
                    self.language_region.password_buffer.push(c);
                    None
                }
                _ => None,
            },
            LanguageRegionDialog::TimeSyncPasswordPrompt => match code {
                KeyCode::Esc => Some(self.language_region.cancel_time_sync_password()),
                KeyCode::Enter => Some(self.language_region.submit_time_sync_password()),
                KeyCode::Backspace => {
                    self.language_region.password_buffer.pop();
                    None
                }
                KeyCode::Char(c) => {
                    self.language_region.password_buffer.push(c);
                    None
                }
                _ => None,
            },
            LanguageRegionDialog::None => None,
        }
    }

    fn handle_wifi_key(&mut self, code: KeyCode) -> Option<String> {
        match self.wifi.mode {
            WifiMode::PasswordPrompt => return self.handle_wifi_password_key(code),
            WifiMode::Browse => {}
        }

        if self.pane_focus == SettingsPaneFocus::Detail {
            match code {
                KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => {
                    self.pane_focus = SettingsPaneFocus::Categories;
                    self.wifi
                        .set_status("WiFi focus returned to categories.".to_string());
                    return Some(String::new());
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.wifi.next_network();
                    return None;
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.wifi.prev_network();
                    return None;
                }
                KeyCode::Char('r') => return Some(self.wifi.scan()),
                KeyCode::Enter => return Some(self.wifi.begin_connect()),
                KeyCode::Char('x') => return Some(self.wifi.disconnect_selected()),
                KeyCode::Char('f') => return Some(self.wifi.forget_selected()),
                _ => {}
            }
        }

        None
    }

    fn handle_wifi_password_key(&mut self, code: KeyCode) -> Option<String> {
        match code {
            KeyCode::Esc => {
                self.wifi.cancel_password();
                Some(String::new())
            }
            KeyCode::Enter => {
                self.wifi.submit_password();
                Some(String::new())
            }
            KeyCode::Backspace => {
                self.wifi.password_buffer.pop();
                None
            }
            KeyCode::Char(c) => {
                self.wifi.password_buffer.push(c);
                None
            }
            _ => None,
        }
    }

    fn handle_bluetooth_key(&mut self, code: KeyCode) -> Option<String> {
        if self.pane_focus != SettingsPaneFocus::Detail {
            return None;
        }

        match code {
            KeyCode::Tab => Some(self.bluetooth.next_tab()),
            KeyCode::BackTab => Some(self.bluetooth.prev_tab()),
            KeyCode::Esc => {
                self.pane_focus = SettingsPaneFocus::Categories;
                self.bluetooth.focus_tabs();
                self.bluetooth
                    .set_status("Bluetooth focus returned to sections.".to_string());
                Some(String::new())
            }
            KeyCode::Left | KeyCode::Char('h') => {
                if self.bluetooth.focus == BluetoothFocus::Content {
                    Some(self.bluetooth.focus_tabs())
                } else {
                    Some(self.bluetooth.prev_tab())
                }
            }
            KeyCode::Right | KeyCode::Char('l') => {
                if self.bluetooth.focus == BluetoothFocus::Tabs {
                    Some(self.bluetooth.next_tab())
                } else {
                    None
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if self.bluetooth.focus == BluetoothFocus::Tabs {
                    Some(self.bluetooth.focus_content())
                } else {
                    self.bluetooth.next_row();
                    None
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if self.bluetooth.focus == BluetoothFocus::Content {
                    self.bluetooth.prev_row();
                }
                None
            }
            KeyCode::Enter => {
                if self.bluetooth.focus == BluetoothFocus::Tabs {
                    Some(self.bluetooth.focus_content())
                } else {
                    Some(self.bluetooth.activate_selected())
                }
            }
            KeyCode::Char('t') => (self.bluetooth.focus == BluetoothFocus::Content)
                .then(|| self.bluetooth.toggle_selected()),
            KeyCode::Char('r') => Some(self.bluetooth.refresh()),
            _ => None,
        }
    }

    fn handle_display_key(&mut self, code: KeyCode) -> Option<String> {
        if self.pane_focus != SettingsPaneFocus::Detail {
            return None;
        }

        if self.display.dialog != DisplayDialog::None {
            return self.handle_display_dialog_key(code);
        }

        match self.display.mode {
            DisplayMode::PreviewActive => match code {
                KeyCode::Esc | KeyCode::Char('v') | KeyCode::Char('V') => {
                    return Some(self.display.revert_preview());
                }
                KeyCode::Char('a') | KeyCode::Char('A') => {
                    return Some(self.display.accept_preview());
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.display.next_display();
                    return None;
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.display.prev_display();
                    return None;
                }
                _ => return Some(String::new()),
            },
            DisplayMode::Browse => {}
        }

        match code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => {
                self.pane_focus = SettingsPaneFocus::Categories;
                self.display
                    .set_status("Display focus returned to categories.".to_string());
                Some(String::new())
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.display.next_display();
                None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.display.prev_display();
                None
            }
            KeyCode::Char('r') => Some(self.display.refresh()),
            KeyCode::Char('e') | KeyCode::Char('E') => Some(self.display.toggle_selected_enabled()),
            KeyCode::Char('R') => Some(self.display.open_resolution_picker()),
            KeyCode::Char('f') | KeyCode::Char('F') => Some(self.display.open_refresh_picker()),
            KeyCode::Char('s') | KeyCode::Char('S') => Some(self.display.open_scale_picker()),
            KeyCode::Enter => Some(self.display.preview_pending()),
            KeyCode::Char('a') | KeyCode::Char('A') => Some(self.display.accept_preview()),
            KeyCode::Char('v') | KeyCode::Char('V') => Some(self.display.revert_preview()),
            _ => None,
        }
    }

    fn handle_display_dialog_key(&mut self, code: KeyCode) -> Option<String> {
        match code {
            KeyCode::Esc => Some(self.display.close_dialog()),
            KeyCode::Down | KeyCode::Char('j') => {
                self.display.next_dialog_option();
                None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.display.prev_dialog_option();
                None
            }
            KeyCode::Enter => Some(self.display.confirm_dialog_selection()),
            _ => None,
        }
    }

    fn handle_power_key(&mut self, code: KeyCode) -> Option<String> {
        if self.pane_focus != SettingsPaneFocus::Detail {
            return None;
        }

        if self.power.dialog != PowerDialog::None {
            return self.handle_power_dialog_key(code);
        }

        match code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => {
                self.pane_focus = SettingsPaneFocus::Categories;
                self.power
                    .set_status("Power focus returned to sections.".to_string());
                Some(String::new())
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.power.next_row();
                None
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.power.prev_row();
                None
            }
            KeyCode::Right | KeyCode::Char('l') => Some(self.power.enter_selected()),
            KeyCode::Enter => Some(self.power.activate_selected()),
            KeyCode::Char(' ') => Some(self.power.toggle_battery_protection()),
            KeyCode::Char('a') | KeyCode::Char('A') => Some(self.power.apply_battery_care()),
            KeyCode::Char('r') => Some(self.power.refresh()),
            _ => None,
        }
    }

    fn handle_power_dialog_key(&mut self, code: KeyCode) -> Option<String> {
        match self.power.dialog {
            PowerDialog::ThresholdPasswordPrompt => match code {
                KeyCode::Esc => Some(self.power.cancel_threshold_password()),
                KeyCode::Enter => Some(self.power.submit_threshold_password()),
                KeyCode::Backspace => {
                    self.power.password_buffer.pop();
                    None
                }
                KeyCode::Char(c) => {
                    self.power.password_buffer.push(c);
                    None
                }
                _ => None,
            },
            PowerDialog::ThresholdValuePicker { .. } => match code {
                KeyCode::Esc => Some(self.power.close_threshold_picker()),
                KeyCode::Down | KeyCode::Char('j') => {
                    self.power.next_threshold_picker_option();
                    None
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.power.prev_threshold_picker_option();
                    None
                }
                KeyCode::Enter => Some(self.power.confirm_threshold_picker()),
                _ => None,
            },
            PowerDialog::None => None,
        }
    }
}

impl LanguageRegionInfo {
    pub fn refresh(&mut self) -> String {
        self.state = self.service.read_state();
        self.last_refresh = Some(Instant::now());
        self.clamp_selected_row();
        self.set_status("Loaded language and region information.".to_string());
        self.status.clone()
    }

    pub fn set_status(&mut self, status: String) {
        self.status = status;
    }

    pub fn last_refresh_label(&self) -> String {
        match self.last_refresh {
            Some(last_refresh) => format!("{}s ago", last_refresh.elapsed().as_secs()),
            None => "never".to_string(),
        }
    }

    pub fn timezone_label(&self) -> String {
        self.state
            .timedate
            .timezone
            .clone()
            .unwrap_or_else(|| "unknown timezone".to_string())
    }

    pub fn locale_label(&self) -> String {
        self.state
            .locale
            .lang
            .clone()
            .or_else(|| self.state.locale.locale_conf_lang.clone())
            .or_else(|| self.state.locale.default_locale_lang.clone())
            .unwrap_or_else(|| "unknown locale".to_string())
    }

    pub fn selected_row_kind(&self) -> LanguageRegionRow {
        LanguageRegionRow::from_index(self.selected_row)
    }

    pub fn selected_row_label(&self) -> &'static str {
        self.selected_row_kind().label()
    }

    pub fn next_row(&mut self) {
        self.selected_row = (self.selected_row + 1) % LanguageRegionRow::ALL.len();
    }

    pub fn prev_row(&mut self) {
        self.selected_row =
            (self.selected_row + LanguageRegionRow::ALL.len() - 1) % LanguageRegionRow::ALL.len();
    }

    pub fn activate_selected(&mut self) -> String {
        match self.selected_row_kind() {
            LanguageRegionRow::Timezone => self.open_timezone_picker(),
            LanguageRegionRow::TimeSync => {
                self.set_status("Press t to toggle time sync.".to_string());
                self.status.clone()
            }
            row => {
                self.set_status(format!(
                    "{} is read-only in this pass. Timezone and Time sync are editable.",
                    row.label()
                ));
                self.status.clone()
            }
        }
    }

    pub fn toggle_time_sync(&mut self) -> String {
        if self.selected_row_kind() != LanguageRegionRow::TimeSync {
            self.set_status("Move to Time sync, then press t to toggle.".to_string());
            return self.status.clone();
        }

        let Some(enabled) = self.next_ntp_enabled_value() else {
            self.set_status(
                "Time sync state is unknown. Press r to force refresh before toggling.".to_string(),
            );
            return self.status.clone();
        };

        match self.service.set_ntp_enabled(enabled) {
            Ok(()) => self.finish_time_sync_apply(enabled),
            Err(TimeRegionError::PermissionDenied) => {
                self.pending_ntp_enabled = Some(enabled);
                self.modal_origin_row = Some(self.selected_row);
                self.password_buffer.clear();
                self.ntp_modal_message = Some(format!(
                    "Administrator password is required to {} time sync.",
                    if enabled { "enable" } else { "disable" }
                ));
                self.dialog = LanguageRegionDialog::TimeSyncPasswordPrompt;
                self.set_status(
                    "Time sync change is waiting for administrator approval.".to_string(),
                );
                self.status.clone()
            }
            Err(err) => {
                self.ntp_modal_message = Some(clean_time_region_error_message(
                    &err,
                    "Time sync could not be changed.",
                ));
                self.set_status(clean_time_region_error_message(
                    &err,
                    "Time sync could not be changed.",
                ));
                self.status.clone()
            }
        }
    }

    pub fn open_timezone_picker(&mut self) -> String {
        match self.service.list_timezones() {
            Ok(zones) if zones.is_empty() => {
                self.timezone_choices.clear();
                self.timezone_filter.clear();
                self.dialog = LanguageRegionDialog::None;
                self.set_status("No timezones were reported by timedatectl.".to_string());
            }
            Ok(zones) => {
                let selected = current_timezone_id(&self.state)
                    .and_then(|current| zones.iter().position(|zone| zone == &current))
                    .unwrap_or(0);
                self.timezone_choices = zones;
                self.timezone_filter.clear();
                self.timezone_modal_message = None;
                self.dialog = LanguageRegionDialog::TimezonePicker { selected };
                self.set_status(
                    "Choose a timezone. Enter applies; Esc cancels without changing the system."
                        .to_string(),
                );
            }
            Err(err) => {
                self.timezone_choices.clear();
                self.timezone_filter.clear();
                self.dialog = LanguageRegionDialog::None;
                self.set_status(friendly_time_region_error(
                    &err,
                    "Timezone choices could not be loaded.",
                ));
            }
        }
        self.status.clone()
    }

    pub fn cancel_timezone_picker(&mut self) -> String {
        self.dialog = LanguageRegionDialog::None;
        self.timezone_filter.clear();
        self.timezone_modal_message = None;
        self.set_status("Timezone change cancelled.".to_string());
        self.status.clone()
    }

    pub fn next_timezone_choice(&mut self) {
        let count = self.filtered_timezone_indices().len();
        if count == 0 {
            return;
        }
        let selected = match self.dialog {
            LanguageRegionDialog::TimezonePicker { selected } => (selected + 1) % count,
            _ => 0,
        };
        self.dialog = LanguageRegionDialog::TimezonePicker { selected };
        self.timezone_modal_message = None;
    }

    pub fn prev_timezone_choice(&mut self) {
        let count = self.filtered_timezone_indices().len();
        if count == 0 {
            return;
        }
        let selected = match self.dialog {
            LanguageRegionDialog::TimezonePicker { selected } => (selected + count - 1) % count,
            _ => 0,
        };
        self.dialog = LanguageRegionDialog::TimezonePicker { selected };
        self.timezone_modal_message = None;
    }

    pub fn push_timezone_filter(&mut self, c: char) {
        if c.is_control() {
            return;
        }
        self.timezone_filter.push(c);
        self.dialog = LanguageRegionDialog::TimezonePicker { selected: 0 };
        self.timezone_modal_message = None;
    }

    pub fn pop_timezone_filter(&mut self) {
        self.timezone_filter.pop();
        self.dialog = LanguageRegionDialog::TimezonePicker { selected: 0 };
        self.timezone_modal_message = None;
    }

    pub fn filtered_timezone_choices(&self) -> Vec<&str> {
        self.filtered_timezone_indices()
            .into_iter()
            .filter_map(|index| self.timezone_choices.get(index).map(String::as_str))
            .collect()
    }

    pub fn selected_timezone_choice(&self) -> Option<String> {
        let filtered = self.filtered_timezone_indices();
        let selected = match self.dialog {
            LanguageRegionDialog::TimezonePicker { selected } => selected,
            _ => 0,
        };
        filtered
            .get(selected)
            .and_then(|index| self.timezone_choices.get(*index))
            .cloned()
    }

    pub fn confirm_timezone_picker(&mut self) -> String {
        let Some(zone) = self.selected_timezone_choice() else {
            self.timezone_modal_message =
                Some("No timezone matches the current filter.".to_string());
            self.set_status("No timezone matches the current filter.".to_string());
            return self.status.clone();
        };

        match self.service.set_timezone(&zone) {
            Ok(()) => self.finish_timezone_apply(zone),
            Err(TimeRegionError::PermissionDenied) => {
                self.pending_timezone = Some(zone);
                self.modal_origin_row = Some(self.selected_row);
                self.password_buffer.clear();
                self.timezone_modal_message =
                    Some("Administrator password is required to apply this timezone.".to_string());
                self.dialog = LanguageRegionDialog::TimezonePasswordPrompt;
                self.set_status(
                    "Timezone change is waiting for administrator approval.".to_string(),
                );
                self.status.clone()
            }
            Err(err) => {
                self.restore_timezone_picker_with_message(
                    &zone,
                    clean_time_region_error_message(&err, "Timezone could not be changed."),
                );
                self.set_status(
                    "Timezone was not changed. The picker is still open for another choice."
                        .to_string(),
                );
                self.status.clone()
            }
        }
    }

    pub fn cancel_timezone_password(&mut self) -> String {
        self.restore_modal_origin_row();
        if let Some(zone) = self.pending_timezone.clone() {
            self.restore_timezone_picker_with_message(
                &zone,
                "Authentication cancelled. Pick another timezone or press Esc to close."
                    .to_string(),
            );
        } else {
            self.dialog = LanguageRegionDialog::TimezonePicker { selected: 0 };
            self.timezone_modal_message = Some(
                "Authentication cancelled. Pick another timezone or press Esc to close."
                    .to_string(),
            );
        }
        self.password_buffer.clear();
        self.pending_timezone = None;
        self.modal_origin_row = None;
        self.set_status("Timezone change cancelled.".to_string());
        self.status.clone()
    }

    pub fn submit_timezone_password(&mut self) -> String {
        let Some(zone) = self.pending_timezone.clone() else {
            self.restore_modal_origin_row();
            self.dialog = LanguageRegionDialog::None;
            self.password_buffer.clear();
            self.modal_origin_row = None;
            self.set_status("No timezone change is waiting for confirmation.".to_string());
            return self.status.clone();
        };

        if self.password_buffer.is_empty() {
            self.set_status("Administrator password cannot be empty.".to_string());
            return self.status.clone();
        }

        match self
            .service
            .set_timezone_with_password(&zone, &self.password_buffer)
        {
            Ok(()) => self.finish_timezone_apply(zone),
            Err(err) => {
                self.restore_modal_origin_row();
                self.restore_timezone_picker_with_message(
                    &zone,
                    clean_time_region_error_message(
                        &err,
                        "Timezone could not be changed with administrator privileges.",
                    ),
                );
                self.password_buffer.clear();
                self.pending_timezone = None;
                self.modal_origin_row = None;
                self.set_status("Timezone was not changed. Authentication failed.".to_string());
                self.status.clone()
            }
        }
    }

    pub fn cancel_time_sync_password(&mut self) -> String {
        self.restore_modal_origin_row();
        self.dialog = LanguageRegionDialog::None;
        self.pending_ntp_enabled = None;
        self.modal_origin_row = None;
        self.password_buffer.clear();
        self.ntp_modal_message = None;
        self.set_status("Time sync change cancelled.".to_string());
        self.status.clone()
    }

    pub fn submit_time_sync_password(&mut self) -> String {
        let Some(enabled) = self.pending_ntp_enabled else {
            self.restore_modal_origin_row();
            self.dialog = LanguageRegionDialog::None;
            self.password_buffer.clear();
            self.modal_origin_row = None;
            self.set_status("No time sync change is waiting for confirmation.".to_string());
            return self.status.clone();
        };

        if self.password_buffer.is_empty() {
            self.ntp_modal_message = Some("Administrator password cannot be empty.".to_string());
            self.set_status("Administrator password cannot be empty.".to_string());
            return self.status.clone();
        }

        match self
            .service
            .set_ntp_enabled_with_password(enabled, &self.password_buffer)
        {
            Ok(()) => self.finish_time_sync_apply(enabled),
            Err(err) => {
                self.restore_modal_origin_row();
                self.password_buffer.clear();
                self.pending_ntp_enabled = None;
                self.modal_origin_row = None;
                self.dialog = LanguageRegionDialog::None;
                self.ntp_modal_message = None;
                self.set_status(clean_time_region_error_message(
                    &err,
                    "Time sync could not be changed.",
                ));
                self.status.clone()
            }
        }
    }

    pub fn masked_timezone_password(&self) -> String {
        "*".repeat(self.password_buffer.chars().count())
    }

    pub fn masked_password(&self) -> String {
        "*".repeat(self.password_buffer.chars().count())
    }

    fn finish_timezone_apply(&mut self, zone: String) -> String {
        self.dialog = LanguageRegionDialog::None;
        self.pending_timezone = None;
        self.restore_modal_origin_row();
        self.modal_origin_row = None;
        self.password_buffer.clear();
        self.timezone_filter.clear();
        self.timezone_modal_message = None;
        self.state = self.service.read_state();
        self.last_refresh = Some(Instant::now());
        self.set_status(format!("Timezone changed to {zone}."));
        self.status.clone()
    }

    fn finish_time_sync_apply(&mut self, enabled: bool) -> String {
        self.dialog = LanguageRegionDialog::None;
        self.pending_ntp_enabled = None;
        self.restore_modal_origin_row();
        self.modal_origin_row = None;
        self.password_buffer.clear();
        self.ntp_modal_message = None;
        self.state = self.service.read_state();
        self.last_refresh = Some(Instant::now());
        self.set_status(format!(
            "Time sync {}.",
            if enabled { "enabled" } else { "disabled" }
        ));
        self.status.clone()
    }

    fn next_ntp_enabled_value(&self) -> Option<bool> {
        match self.ntp_enabled_state() {
            Some(true) => Some(false),
            Some(false) => Some(true),
            None => None,
        }
    }

    pub fn ntp_enabled_state(&self) -> Option<bool> {
        self.state
            .timedate
            .ntp_service
            .as_deref()
            .and_then(parse_ntp_enabled)
    }

    pub fn ntp_status_label(&self) -> &'static str {
        let Some(value) = self.state.timedate.ntp_service.as_deref() else {
            return "unknown";
        };
        if looks_like_unavailable_state(value) {
            "unavailable"
        } else {
            match parse_ntp_enabled(value) {
                Some(true) => "enabled",
                Some(false) => "disabled",
                None => "unknown",
            }
        }
    }

    fn restore_timezone_picker_with_message(&mut self, zone: &str, message: String) {
        let filtered = self.filtered_timezone_indices();
        let global_index = self
            .timezone_choices
            .iter()
            .position(|candidate| candidate == zone);
        let selected = global_index
            .and_then(|target| filtered.iter().position(|index| *index == target))
            .unwrap_or(0);
        self.dialog = LanguageRegionDialog::TimezonePicker { selected };
        self.timezone_modal_message = Some(message);
    }

    fn restore_modal_origin_row(&mut self) {
        if let Some(row) = self.modal_origin_row {
            self.selected_row = row.min(LanguageRegionRow::ALL.len().saturating_sub(1));
        }
    }

    fn filtered_timezone_indices(&self) -> Vec<usize> {
        let filter = self.timezone_filter.trim().to_lowercase();
        self.timezone_choices
            .iter()
            .enumerate()
            .filter_map(|(index, zone)| {
                if filter.is_empty() || zone.to_lowercase().contains(&filter) {
                    Some(index)
                } else {
                    None
                }
            })
            .collect()
    }

    fn clamp_selected_row(&mut self) {
        self.selected_row = self
            .selected_row
            .min(LanguageRegionRow::ALL.len().saturating_sub(1));
    }
}

fn current_timezone_id(state: &TimeRegionState) -> Option<String> {
    state
        .timedate
        .timezone
        .as_deref()
        .and_then(|value| value.split_whitespace().next())
        .map(ToString::to_string)
}

fn friendly_time_region_error(err: &TimeRegionError, fallback: &str) -> String {
    match err {
        TimeRegionError::PermissionDenied => {
            format!("{fallback} Administrator permission is required.")
        }
        TimeRegionError::AuthenticationFailed => {
            format!("{fallback} Authentication failed.")
        }
        TimeRegionError::CommandFailed { message, .. } => format!("{fallback} {message}."),
        TimeRegionError::TimeSyncUnavailable => {
            format!("{fallback} Time sync service is unavailable.")
        }
        TimeRegionError::InvalidTimezone(zone) => {
            format!("{fallback} {zone} is not a valid timedatectl timezone.")
        }
    }
}

fn clean_time_region_error_message(err: &TimeRegionError, fallback: &str) -> String {
    match err {
        TimeRegionError::PermissionDenied => {
            "Administrator permission is required to change the timezone.".to_string()
        }
        TimeRegionError::AuthenticationFailed => format!("{fallback} Authentication failed."),
        TimeRegionError::InvalidTimezone(zone) => {
            format!("{zone} is not in the timedatectl timezone list.")
        }
        TimeRegionError::TimeSyncUnavailable => {
            "Time sync is unavailable because no supported NTP service is configured.".to_string()
        }
        TimeRegionError::CommandFailed { message, .. } => format!("{fallback} {message}."),
    }
}

fn parse_ntp_enabled(value: &str) -> Option<bool> {
    match value.trim().to_lowercase().as_str() {
        "active" | "enabled" | "yes" | "true" | "on" => Some(true),
        "inactive" | "disabled" | "no" | "false" | "off" => Some(false),
        _ => None,
    }
}

fn looks_like_unavailable_state(value: &str) -> bool {
    let lower = value.to_lowercase();
    lower.contains("unavailable")
        || lower.contains("not available")
        || lower.contains("unsupported")
        || lower.contains("not supported")
}

impl BluetoothInfo {
    pub fn refresh(&mut self) -> String {
        self.refresh_with_mode(false);
        self.live_refresh.clear();
        self.status.clone()
    }

    pub fn tick(&mut self) {
        if self.scan_session.timed_out() {
            self.finish_scan_session("Bluetooth scan window finished.".to_string());
            return;
        }

        if !self.scan_session_active() {
            self.last_scan_poll = None;
            return;
        }

        let should_poll = self
            .last_scan_poll
            .is_none_or(|last| last.elapsed().as_millis() >= 1200);
        if should_poll {
            self.refresh_with_mode(true);
            self.last_scan_poll = Some(Instant::now());
        }
    }

    pub fn tick_live_refresh(&mut self) -> Option<String> {
        if let Some(status) = self.poll_live_refresh() {
            return Some(status);
        }

        if self.effective_scanning_active() {
            return None;
        }

        if self
            .live_refresh
            .should_start(BLUETOOTH_LIVE_REFRESH_DEBOUNCE)
        {
            return Some(self.start_live_refresh());
        }

        None
    }

    fn start_live_refresh(&mut self) -> String {
        let service = self.service;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(service.read_state());
        });
        self.live_refresh.start(rx);
        self.set_status("Bluetooth changed; refreshing...".to_string());
        self.status.clone()
    }

    fn poll_live_refresh(&mut self) -> Option<String> {
        match self.live_refresh.poll()? {
            LiveRefreshPoll::Ready(Ok(state)) => {
                self.live_refresh.finish();
                self.apply_live_state(state);
                if self.live_refresh.pending() {
                    self.set_status(
                        "Bluetooth refreshed. Another live change is queued.".to_string(),
                    );
                } else {
                    self.set_status("Bluetooth refreshed from live system event.".to_string());
                }
                Some(self.status.clone())
            }
            LiveRefreshPoll::Ready(Err(err)) => {
                self.live_refresh.finish();
                self.set_status(format!(
                    "{} Press r to force refresh.",
                    friendly_bluetooth_error(&err, "Bluetooth changed, but live refresh failed.")
                ));
                Some(self.status.clone())
            }
            LiveRefreshPoll::Empty => None,
            LiveRefreshPoll::Disconnected => {
                self.live_refresh.finish();
                self.set_status(
                    "Bluetooth live refresh stopped before returning data. Press r to force refresh."
                        .to_string(),
                );
                Some(self.status.clone())
            }
        }
    }

    fn apply_live_state(&mut self, state: BluetoothState) {
        let selection = self.selected_selection_key();
        let scan_session = self.scan_session;
        let last_scan_poll = self.last_scan_poll;

        self.last_refresh = Some(Instant::now());
        self.state = state;
        self.scan_session = scan_session;
        self.last_scan_poll = last_scan_poll;
        self.restore_selection(selection);
    }

    fn refresh_with_mode(&mut self, scanning_tick: bool) {
        match self.service.read_state() {
            Ok(state) => {
                self.selected_row = self.selected_row.min(
                    self.interactive_row_count_for_state(&state)
                        .saturating_sub(1),
                );
                self.last_refresh = Some(Instant::now());
                let scanning_now = state
                    .adapter
                    .as_ref()
                    .map(|adapter| adapter.discovering)
                    .unwrap_or(false);
                self.state = state;
                let adapter_powered = self
                    .state
                    .adapter
                    .as_ref()
                    .map(|adapter| adapter.powered)
                    .unwrap_or(false);
                if !adapter_powered {
                    self.scan_session = BluetoothScanSession::Idle;
                    self.last_scan_poll = None;
                } else if scanning_now && !self.scan_session_active() {
                    self.scan_session = BluetoothScanSession::running_now();
                } else if !scanning_now && !self.scan_session_active() {
                    self.scan_session = BluetoothScanSession::Idle;
                }
                self.set_status(if !self.state.service_available {
                    "Bluetooth is unavailable on this machine right now.".to_string()
                } else if self.state.adapter.is_none() {
                    "Bluetooth service is available, but no adapter was detected.".to_string()
                } else if scanning_now {
                    format!(
                        "Scanning for nearby Bluetooth devices... {} nearby device{} visible right now.",
                        self.state.nearby_devices.len(),
                        if self.state.nearby_devices.len() == 1 { "" } else { "s" }
                    )
                } else if self.scan_session_active() {
                    format!(
                        "Scan session is still open. Waiting for nearby Bluetooth devices... {} device{} visible so far.",
                        self.state.nearby_devices.len(),
                        if self.state.nearby_devices.len() == 1 { "" } else { "s" }
                    )
                } else if scanning_tick {
                    format!(
                        "Bluetooth scan stopped. {} nearby device{} remain visible from the last scan.",
                        self.state.nearby_devices.len(),
                        if self.state.nearby_devices.len() == 1 { "" } else { "s" }
                    )
                } else {
                    format!(
                        "Loaded Bluetooth status. {} paired device{} and {} nearby device{} visible.",
                        self.state.paired_devices.len(),
                        if self.state.paired_devices.len() == 1 { "" } else { "s" },
                        self.state.nearby_devices.len(),
                        if self.state.nearby_devices.len() == 1 { "" } else { "s" }
                    )
                });
            }
            Err(err) => {
                self.last_refresh = Some(Instant::now());
                self.state = BluetoothState::default();
                self.scan_session = BluetoothScanSession::Idle;
                self.last_scan_poll = None;
                self.set_status(friendly_bluetooth_error(
                    &err,
                    "Bluetooth could not be refreshed right now.",
                ));
            }
        }
    }

    pub fn set_status(&mut self, status: String) {
        self.status = status;
    }

    pub fn focus_tabs(&mut self) -> String {
        self.focus = BluetoothFocus::Tabs;
        self.set_status(format!(
            "{} selected. Press Enter to open its rows.",
            self.active_tab.label()
        ));
        self.status.clone()
    }

    pub fn focus_content(&mut self) -> String {
        self.focus = BluetoothFocus::Content;
        if self.interactive_row_count() == 0 {
            self.set_status(format!(
                "{} has no interactive rows yet.",
                self.active_tab.label()
            ));
        } else {
            self.set_status(format!(
                "{} rows focused. {}",
                self.active_tab.label(),
                self.selected_row_label()
            ));
        }
        self.status.clone()
    }

    pub fn last_refresh_label(&self) -> String {
        match self.last_refresh {
            Some(last_refresh) => format!("{}s ago", last_refresh.elapsed().as_secs()),
            None => "never".to_string(),
        }
    }

    pub fn adapter_available(&self) -> bool {
        self.state.adapter.is_some()
    }

    pub fn adapter_powered(&self) -> Option<bool> {
        self.state.adapter.as_ref().map(|adapter| adapter.powered)
    }

    pub fn adapter_discovering(&self) -> Option<bool> {
        self.state
            .adapter
            .as_ref()
            .map(|adapter| adapter.discovering)
    }

    pub fn adapter_discoverable(&self) -> Option<bool> {
        self.state
            .adapter
            .as_ref()
            .map(|adapter| adapter.discoverable)
    }

    pub fn adapter_pairable(&self) -> Option<bool> {
        self.state.adapter.as_ref().map(|adapter| adapter.pairable)
    }

    pub fn adapter_name(&self) -> String {
        self.state
            .adapter
            .as_ref()
            .and_then(|adapter| adapter.alias.clone().or_else(|| adapter.name.clone()))
            .unwrap_or_else(|| "No Bluetooth adapter".to_string())
    }

    pub fn adapter_status_summary(&self) -> String {
        if !self.state.service_available {
            return "Bluetooth unavailable".to_string();
        }

        let Some(adapter) = self.state.adapter.as_ref() else {
            return "No adapter detected".to_string();
        };

        format!(
            "{}  •  {}  •  {}",
            if adapter.powered {
                "powered on"
            } else {
                "powered off"
            },
            if self.effective_scanning_active() {
                "scanning now"
            } else {
                "scan stopped"
            },
            if adapter.discoverable {
                "discoverable"
            } else {
                "hidden"
            }
        )
    }

    pub fn unavailable_message(&self) -> String {
        if !self.state.service_available {
            "BlueZ is not available right now, so Bluetooth controls will appear once the system Bluetooth service is running.".to_string()
        } else {
            "Bluetooth service is available, but no adapter was detected on this machine."
                .to_string()
        }
    }

    pub fn paired_devices(&self) -> &[BluetoothDevice] {
        &self.state.paired_devices
    }

    pub fn pairable_nearby_devices(&self) -> Vec<&BluetoothDevice> {
        self.discovery_visible_devices()
            .into_iter()
            .filter(|device| !device.paired)
            .collect()
    }

    pub fn discovery_visible_devices(&self) -> Vec<&BluetoothDevice> {
        if self.scan_session_active() {
            self.state
                .nearby_devices
                .iter()
                .filter(|device| !device.paired || device.connected || device.trusted)
                .collect()
        } else {
            self.state.nearby_devices.iter().collect()
        }
    }

    pub fn parsed_nearby_count(&self) -> usize {
        self.state.nearby_devices.len()
    }

    pub fn visible_nearby_count(&self) -> usize {
        self.discovery_visible_devices().len()
    }

    pub fn pairable_nearby_count(&self) -> usize {
        self.pairable_nearby_devices().len()
    }

    pub fn known_nearby_count(&self) -> usize {
        self.discovery_visible_devices()
            .into_iter()
            .filter(|device| device.paired)
            .count()
    }

    pub fn nearby_truth_summary(&self) -> String {
        format!(
            "Nearby now: {} seen   {} visible   {} ready to pair   {} known",
            self.parsed_nearby_count(),
            self.visible_nearby_count(),
            self.pairable_nearby_count(),
            self.known_nearby_count()
        )
    }

    pub fn scanning_now(&self) -> bool {
        self.adapter_discovering() == Some(true)
    }

    pub fn effective_scanning_active(&self) -> bool {
        self.scanning_now() || self.scan_session_active()
    }

    pub fn scan_session_active(&self) -> bool {
        self.scan_session.is_active()
    }

    pub fn scan_seconds_remaining(&self) -> Option<u64> {
        self.scan_session.remaining_seconds()
    }

    pub fn scan_activity_note(&self) -> String {
        match (self.scanning_now(), self.scan_seconds_remaining()) {
            (true, Some(remaining)) => format!(
                "Temporary scan active: about {}s left. Nearby results update here without leaving Devices.",
                remaining
            ),
            (false, Some(remaining)) => format!(
                "Scan window still open for about {}s. Nearby devices may keep appearing from the current discovery session.",
                remaining
            ),
            _ => "Snapshot mode: press Enter or t on Scanning to start a temporary live scan, or press r for an immediate refresh.".to_string(),
        }
    }

    pub fn next_row(&mut self) {
        let len = self.interactive_row_count();
        if len > 0 {
            self.selected_row = (self.selected_row + 1) % len;
        }
    }

    pub fn prev_row(&mut self) {
        let len = self.interactive_row_count();
        if len > 0 {
            self.selected_row = if self.selected_row == 0 {
                len - 1
            } else {
                self.selected_row - 1
            };
        }
    }

    pub fn activate_selected(&mut self) -> String {
        match self.selected_row_kind() {
            Some(BluetoothRow::AdapterPower) => self.toggle_adapter_power(),
            Some(BluetoothRow::Discoverable) => self.toggle_discoverable(),
            Some(BluetoothRow::Pairable) => self.toggle_pairable(),
            Some(BluetoothRow::Scanning) => self.toggle_discovery(),
            Some(BluetoothRow::PairedDeviceConnect(index)) => self.toggle_paired_device(index),
            Some(BluetoothRow::PairedDeviceTrust(index)) => self.toggle_paired_device_trust(index),
            Some(BluetoothRow::NearbyDevicePair(index)) => self.pair_nearby_device(index),
            None => {
                self.set_status("No Bluetooth control is selected.".to_string());
                self.status.clone()
            }
        }
    }

    pub fn toggle_selected(&mut self) -> String {
        match self.selected_row_kind() {
            Some(BluetoothRow::AdapterPower)
            | Some(BluetoothRow::Discoverable)
            | Some(BluetoothRow::Pairable)
            | Some(BluetoothRow::Scanning)
            | Some(BluetoothRow::PairedDeviceTrust(_)) => self.activate_selected(),
            Some(BluetoothRow::PairedDeviceConnect(_)) => {
                self.set_status(
                    "This row is an action, not a toggle. Press Enter to connect or disconnect."
                        .to_string(),
                );
                self.status.clone()
            }
            Some(BluetoothRow::NearbyDevicePair(_)) => {
                self.set_status(
                    "This row is an action, not a toggle. Press Enter to start pairing."
                        .to_string(),
                );
                self.status.clone()
            }
            None => {
                self.set_status("No Bluetooth control is selected.".to_string());
                self.status.clone()
            }
        }
    }

    pub fn is_selected_adapter_power_row(&self) -> bool {
        matches!(self.selected_row_kind(), Some(BluetoothRow::AdapterPower))
    }

    pub fn is_selected_scanning_row(&self) -> bool {
        matches!(self.selected_row_kind(), Some(BluetoothRow::Scanning))
    }

    pub fn is_selected_discoverable_row(&self) -> bool {
        matches!(self.selected_row_kind(), Some(BluetoothRow::Discoverable))
    }

    pub fn is_selected_pairable_row(&self) -> bool {
        matches!(self.selected_row_kind(), Some(BluetoothRow::Pairable))
    }

    pub fn is_selected_paired_device_row(&self, index: usize) -> bool {
        matches!(
            self.selected_row_kind(),
            Some(BluetoothRow::PairedDeviceConnect(row)) if row == index
        )
    }

    pub fn is_selected_paired_device_trust_row(&self, index: usize) -> bool {
        matches!(
            self.selected_row_kind(),
            Some(BluetoothRow::PairedDeviceTrust(row)) if row == index
        )
    }

    pub fn is_selected_nearby_device_row(&self, index: usize) -> bool {
        matches!(
            self.selected_row_kind(),
            Some(BluetoothRow::NearbyDevicePair(row)) if row == index
        )
    }

    pub fn selected_row_label(&self) -> String {
        match self.selected_row_kind() {
            Some(BluetoothRow::AdapterPower) => "Selected row: Bluetooth power".to_string(),
            Some(BluetoothRow::Discoverable) => "Selected row: Discoverable".to_string(),
            Some(BluetoothRow::Pairable) => "Selected row: Pairable".to_string(),
            Some(BluetoothRow::Scanning) => {
                if self.effective_scanning_active() {
                    "Selected row: Scanning (Enter/t stops scan)".to_string()
                } else {
                    "Selected row: Scanning (Enter/t starts scan)".to_string()
                }
            }
            Some(BluetoothRow::PairedDeviceConnect(index)) => self
                .paired_devices()
                .get(index)
                .map(|device| {
                    format!(
                        "Selected row: {} connection ({})",
                        bluetooth_device_label(device),
                        bluetooth_device_state_summary(device)
                    )
                })
                .unwrap_or_else(|| "Selected row: Paired device connection".to_string()),
            Some(BluetoothRow::PairedDeviceTrust(index)) => self
                .paired_devices()
                .get(index)
                .map(|device| {
                    format!(
                        "Selected row: {} trust ({})",
                        bluetooth_device_label(device),
                        bluetooth_device_state_summary(device)
                    )
                })
                .unwrap_or_else(|| "Selected row: Paired device trust".to_string()),
            Some(BluetoothRow::NearbyDevicePair(index)) => self
                .pairable_nearby_devices()
                .get(index)
                .map(|device| {
                    format!(
                        "Selected row: {} pairing ({})",
                        bluetooth_device_label(device),
                        bluetooth_device_state_summary(device)
                    )
                })
                .unwrap_or_else(|| "Selected row: Nearby device pair".to_string()),
            None => "Selected row: none".to_string(),
        }
    }

    fn interactive_row_count(&self) -> usize {
        self.interactive_row_count_for_state(&self.state)
    }

    fn interactive_row_count_for_state(&self, state: &BluetoothState) -> usize {
        if !state.service_available || state.adapter.is_none() {
            0
        } else {
            match self.active_tab {
                BluetoothTab::Devices => {
                    4 + state
                        .nearby_devices
                        .iter()
                        .filter(|device| !device.paired)
                        .count()
                        + state.paired_devices.len()
                }
                BluetoothTab::More => {
                    if state.paired_devices.is_empty() {
                        2
                    } else {
                        2 + state.paired_devices.len()
                    }
                }
            }
        }
    }

    fn selected_row_kind(&self) -> Option<BluetoothRow> {
        if !self.state.service_available || self.state.adapter.is_none() {
            return None;
        }

        match self.active_tab {
            BluetoothTab::Devices => match self.selected_row {
                0 => Some(BluetoothRow::AdapterPower),
                1 => Some(BluetoothRow::Scanning),
                2 => Some(BluetoothRow::Discoverable),
                3 => Some(BluetoothRow::Pairable),
                row if row < 4 + self.pairable_nearby_devices().len() => {
                    Some(BluetoothRow::NearbyDevicePair(row - 4))
                }
                row => {
                    let device_index = row.saturating_sub(4 + self.pairable_nearby_devices().len());
                    if device_index < self.state.paired_devices.len() {
                        Some(BluetoothRow::PairedDeviceConnect(device_index))
                    } else {
                        None
                    }
                }
            },
            BluetoothTab::More => match self.selected_row {
                0 => Some(BluetoothRow::Discoverable),
                1 => Some(BluetoothRow::Pairable),
                row => {
                    let device_index = row.saturating_sub(2);
                    if device_index < self.state.paired_devices.len() {
                        Some(BluetoothRow::PairedDeviceTrust(device_index))
                    } else {
                        None
                    }
                }
            },
        }
    }

    fn selected_selection_key(&self) -> Option<BluetoothSelectionKey> {
        match self.selected_row_kind()? {
            BluetoothRow::AdapterPower
            | BluetoothRow::Discoverable
            | BluetoothRow::Pairable
            | BluetoothRow::Scanning => Some(BluetoothSelectionKey::Adapter(self.selected_row)),
            BluetoothRow::PairedDeviceConnect(index) => {
                self.state.paired_devices.get(index).map(|device| {
                    BluetoothSelectionKey::PairedDevice {
                        object_path: device.object_path.clone(),
                        trust_row: false,
                    }
                })
            }
            BluetoothRow::PairedDeviceTrust(index) => {
                self.state.paired_devices.get(index).map(|device| {
                    BluetoothSelectionKey::PairedDevice {
                        object_path: device.object_path.clone(),
                        trust_row: true,
                    }
                })
            }
            BluetoothRow::NearbyDevicePair(index) => {
                self.pairable_nearby_devices().get(index).map(|device| {
                    BluetoothSelectionKey::NearbyDevice {
                        object_path: device.object_path.clone(),
                    }
                })
            }
        }
    }

    fn restore_selection(&mut self, selection: Option<BluetoothSelectionKey>) {
        match selection {
            Some(BluetoothSelectionKey::Adapter(row))
                if matches!(self.active_tab, BluetoothTab::Devices | BluetoothTab::More) =>
            {
                self.selected_row = row.min(self.interactive_row_count().saturating_sub(1));
            }
            Some(BluetoothSelectionKey::PairedDevice {
                object_path,
                trust_row,
            }) => {
                let device_index = self
                    .state
                    .paired_devices
                    .iter()
                    .position(|device| device.object_path == object_path);
                self.selected_row = match (self.active_tab, device_index) {
                    (BluetoothTab::Devices, Some(index)) => {
                        4 + self.pairable_nearby_devices().len() + index
                    }
                    (BluetoothTab::More, Some(index)) if trust_row => 2 + index,
                    _ => self.selected_row,
                }
                .min(self.interactive_row_count().saturating_sub(1));
            }
            Some(BluetoothSelectionKey::NearbyDevice { object_path })
                if self.active_tab == BluetoothTab::Devices =>
            {
                self.selected_row = self
                    .pairable_nearby_devices()
                    .iter()
                    .position(|device| device.object_path == object_path)
                    .map(|index| 4 + index)
                    .unwrap_or(self.selected_row)
                    .min(self.interactive_row_count().saturating_sub(1));
            }
            _ => {
                self.selected_row = self
                    .selected_row
                    .min(self.interactive_row_count().saturating_sub(1));
            }
        }
    }

    pub fn next_tab(&mut self) -> String {
        self.active_tab = self.active_tab.next();
        self.selected_row = 0;
        self.focus_tabs()
    }

    pub fn prev_tab(&mut self) -> String {
        self.active_tab = self.active_tab.prev();
        self.selected_row = 0;
        self.focus_tabs()
    }

    fn toggle_adapter_power(&mut self) -> String {
        let Some(powered) = self.adapter_powered() else {
            self.set_status("No Bluetooth adapter is available.".to_string());
            return self.status.clone();
        };

        match self.service.set_adapter_powered(!powered) {
            Ok(()) => {
                let turned_on = !powered;
                let _ = self.refresh();
                self.set_status(if turned_on {
                    "Bluetooth turned on.".to_string()
                } else {
                    "Bluetooth turned off.".to_string()
                });
                self.status.clone()
            }
            Err(err) => {
                self.set_status(friendly_bluetooth_error(
                    &err,
                    "Bluetooth power could not be changed right now.",
                ));
                self.status.clone()
            }
        }
    }

    fn toggle_discovery(&mut self) -> String {
        let Some(adapter) = self.state.adapter.as_ref() else {
            self.set_status("No Bluetooth adapter is available.".to_string());
            return self.status.clone();
        };

        if !adapter.powered {
            self.set_status("Turn Bluetooth on before starting a scan.".to_string());
            return self.status.clone();
        }

        let result = if adapter.discovering {
            self.service.stop_discovery()
        } else {
            self.service.start_discovery()
        };

        match result {
            Ok(()) => {
                let started = !adapter.discovering;
                if started {
                    self.scan_session = BluetoothScanSession::running_now();
                    self.last_scan_poll = None;
                } else {
                    self.scan_session = BluetoothScanSession::Idle;
                    self.last_scan_poll = None;
                }
                let _ = self.refresh();
                self.set_status(if started {
                    "Bluetooth scan started. Nearby devices will update here automatically during this scan window."
                        .to_string()
                } else {
                    "Bluetooth scan stopped. Nearby devices stay visible until the next refresh."
                        .to_string()
                });
                self.status.clone()
            }
            Err(err) => {
                self.scan_session = BluetoothScanSession::Idle;
                self.last_scan_poll = None;
                self.set_status(friendly_bluetooth_error(
                    &err,
                    "Bluetooth scanning could not be changed right now.",
                ));
                self.status.clone()
            }
        }
    }

    fn finish_scan_session(&mut self, message: String) {
        if self.adapter_discovering() == Some(true) {
            let _ = self.service.stop_discovery();
        }
        self.scan_session = BluetoothScanSession::Idle;
        self.last_scan_poll = None;
        self.refresh_with_mode(false);
        self.set_status(message);
    }

    fn toggle_discoverable(&mut self) -> String {
        let Some(adapter) = self.state.adapter.as_ref() else {
            self.set_status("No Bluetooth adapter is available.".to_string());
            return self.status.clone();
        };

        if !adapter.powered {
            self.set_status("Turn Bluetooth on before making the laptop discoverable.".to_string());
            return self.status.clone();
        }

        let make_discoverable = !adapter.discoverable;
        match self.service.set_adapter_discoverable(make_discoverable) {
            Ok(()) => {
                let _ = self.refresh();
                self.set_status(if make_discoverable {
                    "Laptop is now discoverable to nearby Bluetooth devices.".to_string()
                } else {
                    "Laptop is no longer discoverable.".to_string()
                });
                self.status.clone()
            }
            Err(err) => {
                self.set_status(friendly_bluetooth_error(
                    &err,
                    "Discoverable mode could not be changed right now.",
                ));
                self.status.clone()
            }
        }
    }

    fn toggle_pairable(&mut self) -> String {
        let Some(adapter) = self.state.adapter.as_ref() else {
            self.set_status("No Bluetooth adapter is available.".to_string());
            return self.status.clone();
        };

        if !adapter.powered {
            self.set_status("Turn Bluetooth on before making the laptop pairable.".to_string());
            return self.status.clone();
        }

        let make_pairable = !adapter.pairable;
        match self.service.set_adapter_pairable(make_pairable) {
            Ok(()) => {
                let _ = self.refresh();
                self.set_status(if make_pairable {
                    "Laptop is now ready to accept Bluetooth pairing requests.".to_string()
                } else {
                    "Laptop is no longer accepting new Bluetooth pairing requests.".to_string()
                });
                self.status.clone()
            }
            Err(err) => {
                self.set_status(friendly_bluetooth_error(
                    &err,
                    "Pairable mode could not be changed right now.",
                ));
                self.status.clone()
            }
        }
    }

    fn toggle_paired_device(&mut self, index: usize) -> String {
        let Some(device) = self.paired_devices().get(index).cloned() else {
            self.set_status("No paired Bluetooth device is selected.".to_string());
            return self.status.clone();
        };

        let result = if device.connected {
            self.service.disconnect_device(&device.object_path)
        } else {
            self.service.connect_device(&device.object_path)
        };

        match result {
            Ok(()) => {
                let _ = self.refresh();
                if device.connected {
                    self.set_status(format!("Disconnected {}.", bluetooth_device_label(&device)));
                    return self.status.clone();
                }

                if let Some(updated) = self.find_device_by_path(device.object_path.as_str()) {
                    self.set_status(bluetooth_connect_result_message(updated));
                } else {
                    self.set_status(format!(
                        "Connect request was sent for {}, but the device state could not be refreshed clearly yet.",
                        bluetooth_device_label(&device)
                    ));
                }
                self.status.clone()
            }
            Err(err) => {
                self.set_status(friendly_bluetooth_error(
                    &err,
                    if device.connected {
                        "Bluetooth device could not be disconnected right now."
                    } else {
                        "Bluetooth device could not be connected right now."
                    },
                ));
                self.status.clone()
            }
        }
    }

    fn toggle_paired_device_trust(&mut self, index: usize) -> String {
        let Some(device) = self.paired_devices().get(index).cloned() else {
            self.set_status("No paired Bluetooth device is selected.".to_string());
            return self.status.clone();
        };

        let make_trusted = !device.trusted;
        match self
            .service
            .set_device_trusted(&device.object_path, make_trusted)
        {
            Ok(()) => {
                let _ = self.refresh();
                self.set_status(if make_trusted {
                    format!(
                        "Trusted {} for future Bluetooth use.",
                        bluetooth_device_label(&device)
                    )
                } else {
                    format!("Removed trust for {}.", bluetooth_device_label(&device))
                });
                self.status.clone()
            }
            Err(err) => {
                self.set_status(friendly_bluetooth_error(
                    &err,
                    if make_trusted {
                        "Bluetooth device could not be trusted right now."
                    } else {
                        "Bluetooth device could not be untrusted right now."
                    },
                ));
                self.status.clone()
            }
        }
    }

    fn find_device_by_path(&self, object_path: &str) -> Option<&BluetoothDevice> {
        self.state
            .paired_devices
            .iter()
            .find(|device| device.object_path == object_path)
            .or_else(|| {
                self.state
                    .nearby_devices
                    .iter()
                    .find(|device| device.object_path == object_path)
            })
    }

    fn pair_nearby_device(&mut self, index: usize) -> String {
        let Some(device) = self
            .pairable_nearby_devices()
            .get(index)
            .map(|device| (*device).clone())
        else {
            self.set_status("No nearby Bluetooth device is selected.".to_string());
            return self.status.clone();
        };

        match self.service.pair_device(&device.object_path) {
            Ok(()) => {
                let _ = self.refresh();
                if let Some(updated) = self.find_device_by_path(device.object_path.as_str()) {
                    if updated.paired {
                        self.set_status(format!(
                            "Paired {}. Trust it next if you want the laptop to accept future connections more smoothly.",
                            bluetooth_device_label(updated)
                        ));
                    } else {
                        self.set_status(format!(
                            "Pair request was sent for {}. If a system Bluetooth prompt appeared, complete it there.",
                            bluetooth_device_label(updated)
                        ));
                    }
                } else {
                    self.set_status(format!(
                        "Pair request was sent for {}. If BlueZ needs confirmation, complete it through the active Bluetooth agent.",
                        bluetooth_device_label(&device)
                    ));
                }
                self.status.clone()
            }
            Err(err) => {
                self.set_status(friendly_bluetooth_pair_error(
                    &err,
                    "Bluetooth pairing could not be started right now.",
                ));
                self.status.clone()
            }
        }
    }
}

impl PowerInfo {
    pub fn tick_live_refresh(&mut self) -> Option<String> {
        if let Some(status) = self.poll_live_refresh() {
            return Some(status);
        }

        if self.live_refresh.should_start(POWER_LIVE_REFRESH_DEBOUNCE) {
            return Some(self.start_live_refresh());
        }

        None
    }

    fn start_live_refresh(&mut self) -> String {
        let service = self.service;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(service.read_state());
        });
        self.live_refresh.start(rx);
        self.set_status("Power changed. Refreshing in background.".to_string());
        self.status.clone()
    }

    fn poll_live_refresh(&mut self) -> Option<String> {
        match self.live_refresh.poll()? {
            LiveRefreshPoll::Ready(Ok(state)) => {
                self.live_refresh.finish();
                self.apply_live_state(state);
                if self.live_refresh.pending() {
                    self.set_status("Power refreshed. Another live change is queued.".to_string());
                } else {
                    self.set_status("Power refreshed from live system event.".to_string());
                }
                Some(self.status.clone())
            }
            LiveRefreshPoll::Ready(Err(err)) => {
                self.live_refresh.finish();
                self.set_status(friendly_power_error(
                    &err,
                    "Power changed, but live refresh failed.",
                ));
                Some(self.status.clone())
            }
            LiveRefreshPoll::Empty => None,
            LiveRefreshPoll::Disconnected => {
                self.live_refresh.finish();
                self.set_status("Power live refresh stopped before returning data.".to_string());
                Some(self.status.clone())
            }
        }
    }

    fn apply_live_state(&mut self, state: PowerState) {
        let selected_profile = self
            .selected_profile_option()
            .map(|option| option.profile.clone());
        let preserve_staged_battery_care = self.dialog != PowerDialog::None
            || self.pending_thresholds.is_some()
            || self.battery_care_dirty();

        self.selected_profile = selected_profile
            .as_ref()
            .and_then(|profile| {
                state
                    .available_profiles
                    .iter()
                    .position(|option| &option.profile == profile)
            })
            .or_else(|| current_profile_index(&state))
            .unwrap_or(0);
        self.selected_row = self.selected_row.min(
            self.interactive_row_count_for_state(&state)
                .saturating_sub(1),
        );
        self.last_refresh = Some(Instant::now());
        self.state = Some(state);

        if !preserve_staged_battery_care {
            self.sync_staged_thresholds_from_current();
        }
    }

    pub fn refresh(&mut self) -> String {
        match self.service.read_state() {
            Ok(state) => {
                self.selected_profile = current_profile_index(&state).unwrap_or(0);
                self.selected_row = self.selected_row.min(
                    self.interactive_row_count_for_state(&state)
                        .saturating_sub(1),
                );
                self.last_refresh = Some(Instant::now());
                self.live_refresh.clear();
                self.staged_threshold_enabled = state
                    .capabilities
                    .battery_thresholds
                    .as_ref()
                    .map(|thresholds| thresholds.enabled);
                self.staged_start_percent = state
                    .capabilities
                    .battery_thresholds
                    .as_ref()
                    .map(|thresholds| thresholds.start_percent);
                self.staged_end_percent = state
                    .capabilities
                    .battery_thresholds
                    .as_ref()
                    .map(|thresholds| thresholds.end_percent);
                self.state = Some(state);
                self.dialog = PowerDialog::None;
                self.pending_thresholds = None;
                self.set_status("Loaded battery and power information.".to_string());
                self.status.clone()
            }
            Err(err) => {
                self.last_refresh = Some(Instant::now());
                self.state = None;
                self.live_refresh.clear();
                self.dialog = PowerDialog::None;
                self.pending_thresholds = None;
                self.staged_threshold_enabled = None;
                self.staged_start_percent = None;
                self.staged_end_percent = None;
                self.set_status(friendly_power_error(
                    &err,
                    "Power information could not be refreshed right now.",
                ));
                self.status.clone()
            }
        }
    }

    pub fn set_status(&mut self, status: String) {
        self.status = status;
    }

    pub fn last_refresh_label(&self) -> String {
        match self.last_refresh {
            Some(last_refresh) => format!("{}s ago", last_refresh.elapsed().as_secs()),
            None => "never".to_string(),
        }
    }

    pub fn battery_summary(&self) -> String {
        let Some(battery) = self.state.as_ref().and_then(|state| state.battery.as_ref()) else {
            return "Battery information unavailable".to_string();
        };

        let percentage = battery
            .percentage
            .map(|value| format!("{value:.0}%"))
            .unwrap_or_else(|| "unknown level".to_string());

        let mut summary = format!(
            "{} battery  •  {}",
            battery_state_label(&battery.state),
            percentage,
        );
        if let Some(duration) = battery.time_remaining {
            summary.push_str(&format!("  •  {}", format_remaining(duration)));
        }
        summary
    }

    pub fn ac_summary(&self) -> String {
        match self.state.as_ref().and_then(|state| state.ac_online) {
            Some(true) => "Power adapter connected".to_string(),
            Some(false) => "Running on battery".to_string(),
            None => "Power adapter state unavailable".to_string(),
        }
    }

    pub fn charging_now_label(&self) -> String {
        let label = match self
            .state
            .as_ref()
            .and_then(|state| state.battery.as_ref())
            .map(|battery| &battery.state)
        {
            Some(BatteryState::Charging) => "yes",
            Some(BatteryState::FullyCharged) => "no",
            Some(BatteryState::Discharging) => "no",
            Some(BatteryState::PendingCharge) => "waiting",
            Some(BatteryState::PendingDischarge) => "waiting",
            Some(BatteryState::Empty) => "no",
            Some(BatteryState::Unknown(_)) | None => "unknown",
        };

        format!("Charging now: {label}")
    }

    pub fn current_profile_label(&self) -> String {
        self.state
            .as_ref()
            .and_then(|state| state.current_profile.as_ref())
            .map(power_profile_label)
            .unwrap_or_else(|| "unknown".to_string())
    }

    pub fn selected_profile_option(&self) -> Option<&PowerProfileOption> {
        self.state
            .as_ref()
            .and_then(|state| state.available_profiles.get(self.selected_profile))
    }

    pub fn is_selected_profile_row(&self, index: usize) -> bool {
        matches!(self.selected_row_kind(), Some(PowerRow::Profile(row)) if row == index)
    }

    pub fn is_selected_battery_protection_row(&self) -> bool {
        matches!(self.selected_row_kind(), Some(PowerRow::BatteryProtection))
    }

    pub fn is_selected_resume_below_row(&self) -> bool {
        matches!(self.selected_row_kind(), Some(PowerRow::ResumeBelow))
    }

    pub fn is_selected_max_charge_row(&self) -> bool {
        matches!(self.selected_row_kind(), Some(PowerRow::MaxCharge))
    }

    pub fn is_selected_apply_battery_care_row(&self) -> bool {
        matches!(self.selected_row_kind(), Some(PowerRow::ApplyBatteryCare))
    }

    pub fn available_profiles(&self) -> &[PowerProfileOption] {
        self.state
            .as_ref()
            .map(|state| state.available_profiles.as_slice())
            .unwrap_or(&[])
    }

    pub fn capabilities(&self) -> Option<&PowerCapabilities> {
        self.state.as_ref().map(|state| &state.capabilities)
    }

    pub fn battery_health(&self) -> Option<&BatteryHealthInfo> {
        self.capabilities()
            .and_then(|capabilities| capabilities.battery_health.as_ref())
    }

    pub fn battery_care_summary(&self) -> Option<String> {
        let thresholds = self.thresholds()?;
        let battery = self.state.as_ref().and_then(|state| state.battery.as_ref());
        let ac_online = self.state.as_ref().and_then(|state| state.ac_online);

        if !thresholds.enabled {
            return Some(format!(
                "Battery protection is off. The laptop can charge normally to 100% while plugged in. The configured threshold pair is still {}% / {}% for the next time protection is enabled.",
                thresholds.start_percent, thresholds.end_percent
            ));
        }

        let behavior = match (ac_online, battery.map(|battery| &battery.state)) {
            (Some(true), Some(BatteryState::Charging)) => {
                "The laptop is charging within the selected protection limits."
            }
            (Some(true), Some(BatteryState::FullyCharged | BatteryState::PendingCharge)) => {
                "The laptop may be intentionally holding charge to protect battery lifespan."
            }
            (Some(true), _) => {
                "The laptop is plugged in and using its current battery care policy."
            }
            (Some(false), _) => {
                "Battery care limits will apply the next time the laptop is plugged in."
            }
            (None, _) => "Battery care limits are available on this hardware.",
        };

        Some(format!(
            "Charge limit: recharge below {}% and stop near {}%. {}",
            thresholds.start_percent, thresholds.end_percent, behavior
        ))
    }

    pub fn thresholds(&self) -> Option<&BatteryChargeThresholds> {
        self.capabilities()
            .and_then(|capabilities| capabilities.battery_thresholds.as_ref())
    }

    pub fn has_battery_care_section(&self) -> bool {
        self.thresholds().is_some()
    }

    pub fn battery_protection_enabled(&self) -> Option<bool> {
        self.staged_threshold_enabled_value()
    }

    pub fn displayed_resume_below(&self) -> Option<u8> {
        self.staged_start_percent_value()
    }

    pub fn displayed_max_charge(&self) -> Option<u8> {
        self.staged_end_percent_value()
    }

    pub fn battery_care_requires_admin(&self) -> bool {
        self.thresholds()
            .map(|thresholds| thresholds.requires_elevation)
            .unwrap_or(false)
    }

    pub fn battery_care_verified(&self) -> bool {
        self.thresholds()
            .map(|thresholds| thresholds.verified)
            .unwrap_or(false)
    }

    pub fn battery_care_status_label(&self) -> Option<String> {
        let thresholds = self.thresholds()?;
        Some(if !thresholds.enabled {
            "Applied setting: Full charge to 100%".to_string()
        } else if thresholds.verified {
            format!(
                "Applied setting: stop near {}% and resume below {}%",
                thresholds.end_percent, thresholds.start_percent
            )
        } else {
            format!(
                "Hardware setting: stop near {}% and resume below {}%",
                thresholds.end_percent, thresholds.start_percent
            )
        })
    }

    pub fn staged_battery_care_label(&self) -> Option<String> {
        if !self.battery_care_dirty() {
            return None;
        }
        let enabled = self.staged_threshold_enabled_value()?;
        let max_charge = self.staged_end_percent_value()?;
        let resume_below = self.staged_start_percent_value()?;

        Some(if !enabled {
            "Pending change: Full charge to 100%".to_string()
        } else {
            format!("Pending change: stop near {max_charge}% and resume below {resume_below}%")
        })
    }

    pub fn has_battery_health_section(&self) -> bool {
        self.battery_health().is_some_and(|health| {
            health.health.is_some()
                || health.cycle_count.is_some()
                || health.capacity_level.is_some()
                || health.technology.is_some()
                || health.manufacturer.is_some()
                || health.model_name.is_some()
        })
    }

    pub fn has_advanced_features_section(&self) -> bool {
        self.capabilities()
            .is_some_and(|capabilities| !capabilities.profile_actions.is_empty())
    }

    pub fn next_row(&mut self) {
        let len = self.interactive_row_count();
        if len > 0 {
            self.selected_row = (self.selected_row + 1) % len;
        }
    }

    pub fn prev_row(&mut self) {
        let len = self.interactive_row_count();
        if len > 0 {
            self.selected_row = if self.selected_row == 0 {
                len - 1
            } else {
                self.selected_row - 1
            };
        }
    }

    pub fn activate_selected(&mut self) -> String {
        match self.selected_row_kind() {
            Some(PowerRow::Profile(index)) => self.apply_profile_index(index),
            Some(PowerRow::BatteryProtection) => self.toggle_battery_protection(),
            Some(PowerRow::ResumeBelow) => {
                self.open_threshold_picker(PowerThresholdField::ResumeBelow)
            }
            Some(PowerRow::MaxCharge) => self.open_threshold_picker(PowerThresholdField::MaxCharge),
            Some(PowerRow::ApplyBatteryCare) => self.apply_battery_care(),
            None => {
                self.set_status("No power control is selected.".to_string());
                self.status.clone()
            }
        }
    }

    pub fn enter_selected(&mut self) -> String {
        match self.selected_row_kind() {
            Some(PowerRow::ResumeBelow) => {
                self.open_threshold_picker(PowerThresholdField::ResumeBelow)
            }
            Some(PowerRow::MaxCharge) => self.open_threshold_picker(PowerThresholdField::MaxCharge),
            _ => String::new(),
        }
    }

    pub fn toggle_battery_protection(&mut self) -> String {
        let Some(thresholds) = self.thresholds().cloned() else {
            self.set_status("Battery protection is not available on this machine.".to_string());
            return self.status.clone();
        };
        self.ensure_staged_thresholds();
        let new_value = !self
            .staged_threshold_enabled_value()
            .unwrap_or(thresholds.enabled);
        self.staged_threshold_enabled = Some(new_value);
        if !new_value {
            self.staged_start_percent = Some(95);
            self.staged_end_percent = Some(100);
        } else if self
            .staged_end_percent_value()
            .unwrap_or(thresholds.end_percent)
            >= 100
        {
            self.staged_start_percent = Some(75);
            self.staged_end_percent = Some(95);
        }
        self.set_status(if new_value {
            "Battery protection staged. Press A or move to Apply and press → to confirm."
                .to_string()
        } else {
            "Full-charge mode staged. Press A or move to Apply and press → to confirm.".to_string()
        });
        self.status.clone()
    }

    pub fn apply_battery_care(&mut self) -> String {
        let Some(thresholds) = self.thresholds().cloned() else {
            self.set_status("Battery protection is not available on this machine.".to_string());
            return self.status.clone();
        };
        self.ensure_staged_thresholds();
        let enabled = self
            .staged_threshold_enabled_value()
            .unwrap_or(thresholds.enabled);
        let start_percent = self
            .staged_start_percent_value()
            .unwrap_or(thresholds.start_percent);
        let end_percent = self
            .staged_end_percent_value()
            .unwrap_or(thresholds.end_percent);

        if !self.battery_care_dirty() {
            self.set_status(
                "Battery protection already matches the active hardware setting.".to_string(),
            );
            return self.status.clone();
        }

        let result = if enabled {
            self.service
                .set_battery_charge_thresholds(start_percent, end_percent, None)
        } else {
            self.service
                .set_battery_charge_threshold_enabled(false, None)
        };

        match result {
            Ok(()) => self.finish_battery_care_attempt(start_percent, end_percent, enabled, None),
            Err(PowerServiceError::PermissionDenied { .. }) => {
                self.pending_thresholds = Some(if enabled {
                    (start_percent, end_percent)
                } else {
                    FULL_CHARGE_SENTINEL
                });
                self.dialog = PowerDialog::ThresholdPasswordPrompt;
                self.password_buffer.clear();
                self.set_status(
                    "Review complete. Administrator password is required to apply battery care changes."
                        .to_string(),
                );
                self.status.clone()
            }
            Err(err) => self.finish_battery_care_attempt(
                start_percent,
                end_percent,
                enabled,
                Some(friendly_power_error(
                    &err,
                    "Battery protection could not be updated right now.",
                )),
            ),
        }
    }

    pub fn submit_threshold_password(&mut self) -> String {
        let Some((start_percent, end_percent)) = self.pending_thresholds else {
            self.dialog = PowerDialog::None;
            self.password_buffer.clear();
            self.set_status("No battery care change is waiting for confirmation.".to_string());
            return self.status.clone();
        };

        if self.password_buffer.is_empty() {
            self.set_status("Administrator password cannot be empty.".to_string());
            return self.status.clone();
        }

        let password = self.password_buffer.clone();
        let result = if (start_percent, end_percent) == FULL_CHARGE_SENTINEL {
            self.service
                .set_battery_charge_threshold_enabled(false, Some(&password))
        } else {
            self.service
                .set_battery_charge_thresholds(start_percent, end_percent, Some(&password))
        };

        match result {
            Ok(()) => self.finish_battery_care_attempt(
                start_percent,
                end_percent,
                (start_percent, end_percent) != FULL_CHARGE_SENTINEL,
                None,
            ),
            Err(err) => self.finish_battery_care_attempt(
                start_percent,
                end_percent,
                (start_percent, end_percent) != FULL_CHARGE_SENTINEL,
                Some(friendly_power_error(
                    &err,
                    "Battery protection could not be updated right now.",
                )),
            ),
        }
    }

    pub fn cancel_threshold_password(&mut self) -> String {
        if let Some((start_percent, end_percent)) = self.pending_thresholds {
            let enabled = (start_percent, end_percent) != FULL_CHARGE_SENTINEL;
            if self.current_battery_care_matches(
                if enabled { start_percent } else { 95 },
                if enabled { end_percent } else { 100 },
                enabled,
            ) {
                self.dialog = PowerDialog::None;
                self.pending_thresholds = None;
                self.password_buffer.clear();
                self.sync_staged_thresholds_from_current();
                self.set_status("Battery protection is already applied.".to_string());
                return self.status.clone();
            }
        }
        self.dialog = PowerDialog::None;
        self.pending_thresholds = None;
        self.password_buffer.clear();
        self.set_status("Battery care change cancelled.".to_string());
        self.status.clone()
    }

    pub fn masked_password(&self) -> String {
        "*".repeat(self.password_buffer.chars().count())
    }

    fn threshold_picker_values(&self, field: PowerThresholdField) -> Vec<u8> {
        let Some(thresholds) = self.thresholds() else {
            return Vec::new();
        };

        match field {
            PowerThresholdField::ResumeBelow => {
                let end = self
                    .staged_end_percent_value()
                    .unwrap_or(thresholds.end_percent);
                let min = 50;
                let max = end.saturating_sub(5).max(min);
                (min..=max).step_by(5).collect()
            }
            PowerThresholdField::MaxCharge => {
                let start = self
                    .staged_start_percent_value()
                    .unwrap_or(thresholds.start_percent);
                let min = (start + 5).max(60);
                (min..=100).step_by(5).collect()
            }
        }
    }

    fn open_threshold_picker(&mut self, field: PowerThresholdField) -> String {
        if self.thresholds().is_none() {
            self.set_status("Battery protection is not available on this machine.".to_string());
            return self.status.clone();
        }

        self.ensure_staged_thresholds();
        let options = self.threshold_picker_values(field);
        if options.is_empty() {
            self.set_status("No battery care values are available for this field.".to_string());
            return self.status.clone();
        }

        let current_value = match field {
            PowerThresholdField::ResumeBelow => self.displayed_resume_below().unwrap_or(75),
            PowerThresholdField::MaxCharge => self.displayed_max_charge().unwrap_or(95),
        };
        let selected = options
            .iter()
            .position(|value| *value == current_value)
            .unwrap_or(0);
        self.dialog = PowerDialog::ThresholdValuePicker { field, selected };
        self.set_status(match field {
            PowerThresholdField::ResumeBelow => {
                "Resume-below picker open. Choose when charging should start again.".to_string()
            }
            PowerThresholdField::MaxCharge => {
                "Max-charge picker open. Choose when charging should stop.".to_string()
            }
        });
        self.status.clone()
    }

    pub fn close_threshold_picker(&mut self) -> String {
        self.dialog = PowerDialog::None;
        self.set_status("Battery Care picker closed.".to_string());
        self.status.clone()
    }

    pub fn next_threshold_picker_option(&mut self) {
        if let PowerDialog::ThresholdValuePicker { field, selected } = self.dialog {
            let len = self.threshold_picker_values(field).len();
            if len > 0 {
                self.dialog = PowerDialog::ThresholdValuePicker {
                    field,
                    selected: (selected + 1) % len,
                };
            }
        }
    }

    pub fn prev_threshold_picker_option(&mut self) {
        if let PowerDialog::ThresholdValuePicker { field, selected } = self.dialog {
            let len = self.threshold_picker_values(field).len();
            if len > 0 {
                self.dialog = PowerDialog::ThresholdValuePicker {
                    field,
                    selected: if selected == 0 { len - 1 } else { selected - 1 },
                };
            }
        }
    }

    pub fn confirm_threshold_picker(&mut self) -> String {
        let PowerDialog::ThresholdValuePicker { field, selected } = self.dialog else {
            return String::new();
        };

        let options = self.threshold_picker_values(field);
        let Some(value) = options.get(selected).copied() else {
            self.set_status("The selected battery care value is no longer available.".to_string());
            return self.status.clone();
        };

        self.ensure_staged_thresholds();
        match field {
            PowerThresholdField::ResumeBelow => {
                self.staged_start_percent = Some(value);
                self.staged_threshold_enabled = Some(true);
                self.dialog = PowerDialog::None;
                self.set_status(format!(
                    "Resume charging below staged at {value}%. Press Enter on Apply or A to confirm."
                ));
            }
            PowerThresholdField::MaxCharge => {
                self.staged_end_percent = Some(value);
                self.staged_threshold_enabled = Some(value < 100);
                if value == 100 {
                    self.staged_start_percent = Some(95);
                }
                self.dialog = PowerDialog::None;
                self.set_status(if value == 100 {
                    "Full-charge mode staged. Press Enter on Apply or A to confirm.".to_string()
                } else {
                    format!("Max charge staged at {value}%. Press Enter on Apply or A to confirm.")
                });
            }
        }
        self.status.clone()
    }

    fn interactive_row_count(&self) -> usize {
        self.state
            .as_ref()
            .map(|state| self.interactive_row_count_for_state(state))
            .unwrap_or(0)
    }

    fn interactive_row_count_for_state(&self, state: &PowerState) -> usize {
        state.available_profiles.len()
            + usize::from(state.capabilities.battery_thresholds.is_some()) * 4
    }

    fn selected_row_kind(&self) -> Option<PowerRow> {
        let profile_count = self.available_profiles().len();
        if self.selected_row < profile_count {
            return Some(PowerRow::Profile(self.selected_row));
        }

        if self.thresholds().is_some() {
            return match self.selected_row.saturating_sub(profile_count) {
                0 => Some(PowerRow::BatteryProtection),
                1 => Some(PowerRow::ResumeBelow),
                2 => Some(PowerRow::MaxCharge),
                3 => Some(PowerRow::ApplyBatteryCare),
                _ => None,
            };
        }

        None
    }

    fn apply_profile_index(&mut self, index: usize) -> String {
        self.selected_profile = index;
        let Some(option) = self.selected_profile_option().cloned() else {
            self.set_status("No power mode is selected.".to_string());
            return self.status.clone();
        };

        if option.is_active {
            self.set_status(format!(
                "\"{}\" is already active.",
                power_profile_label(&option.profile)
            ));
            return self.status.clone();
        }

        match self.service.set_power_profile(option.profile.clone()) {
            Ok(()) => {
                self.set_status(format!(
                    "Switched to the \"{}\" power mode.",
                    power_profile_label(&option.profile)
                ));
                let _ = self.refresh();
                self.status.clone()
            }
            Err(err) => {
                self.set_status(friendly_power_error(
                    &err,
                    "The selected power mode could not be applied right now.",
                ));
                self.status.clone()
            }
        }
    }

    fn ensure_staged_thresholds(&mut self) {
        if self.staged_threshold_enabled.is_some()
            && self.staged_start_percent.is_some()
            && self.staged_end_percent.is_some()
        {
            return;
        }

        if let Some(thresholds) = self.thresholds().cloned() {
            self.staged_threshold_enabled
                .get_or_insert(thresholds.enabled);
            self.staged_start_percent
                .get_or_insert(thresholds.start_percent);
            self.staged_end_percent
                .get_or_insert(thresholds.end_percent);
        }
    }

    fn sync_staged_thresholds_from_current(&mut self) {
        if let Some(thresholds) = self.thresholds().cloned() {
            self.staged_threshold_enabled = Some(thresholds.enabled);
            self.staged_start_percent = Some(thresholds.start_percent);
            self.staged_end_percent = Some(thresholds.end_percent);
        }
    }

    fn staged_threshold_enabled_value(&self) -> Option<bool> {
        self.staged_threshold_enabled
            .or_else(|| self.thresholds().map(|thresholds| thresholds.enabled))
    }

    fn staged_start_percent_value(&self) -> Option<u8> {
        self.staged_start_percent
            .or_else(|| self.thresholds().map(|thresholds| thresholds.start_percent))
    }

    fn staged_end_percent_value(&self) -> Option<u8> {
        self.staged_end_percent
            .or_else(|| self.thresholds().map(|thresholds| thresholds.end_percent))
    }

    pub fn battery_care_dirty(&self) -> bool {
        let Some(thresholds) = self.thresholds() else {
            return false;
        };
        self.staged_threshold_enabled_value() != Some(thresholds.enabled)
            || self.staged_start_percent_value() != Some(thresholds.start_percent)
            || self.staged_end_percent_value() != Some(thresholds.end_percent)
    }

    fn current_battery_care_matches(
        &self,
        start_percent: u8,
        end_percent: u8,
        enabled: bool,
    ) -> bool {
        self.thresholds().is_some_and(|thresholds| {
            thresholds.enabled == enabled
                && thresholds.start_percent == start_percent
                && thresholds.end_percent == end_percent
        })
    }

    fn finish_battery_care_attempt(
        &mut self,
        start_percent: u8,
        end_percent: u8,
        enabled: bool,
        failure_message: Option<String>,
    ) -> String {
        let _ = self.refresh();

        let target_start = if enabled { start_percent } else { 95 };
        let target_end = if enabled { end_percent } else { 100 };

        if self.current_battery_care_matches(target_start, target_end, enabled) {
            self.dialog = PowerDialog::None;
            self.pending_thresholds = None;
            self.password_buffer.clear();
            self.sync_staged_thresholds_from_current();
            if !enabled {
                self.set_status(
                    "Battery protection turned off. The laptop can charge to 100%.".to_string(),
                );
            } else if self.battery_care_verified() {
                self.set_status(format!(
                    "Battery protection applied. Charging stops near {end_percent}% and resumes below {start_percent}%."
                ));
            } else {
                self.set_status(format!(
                    "Battery protection saved in the hardware path. Charging stops near {end_percent}% and resumes below {start_percent}%."
                ));
            }
            return self.status.clone();
        }

        if let Some(message) = failure_message {
            self.set_status(message);
        } else {
            self.set_status("Battery protection could not be updated right now.".to_string());
        }
        self.status.clone()
    }
}

fn friendly_bluetooth_error(err: &BluetoothServiceError, fallback: &str) -> String {
    match err {
        BluetoothServiceError::Unavailable { .. } => {
            "Bluetooth is unavailable right now.".to_string()
        }
        BluetoothServiceError::CommandFailed { command, .. } if *command == "busctl" => {
            fallback.to_string()
        }
        BluetoothServiceError::Parse { .. } | BluetoothServiceError::CommandFailed { .. } => {
            fallback.to_string()
        }
    }
}

fn friendly_bluetooth_pair_error(err: &BluetoothServiceError, fallback: &str) -> String {
    match err {
        BluetoothServiceError::CommandFailed { stderr, .. } => {
            if stderr.contains("AuthenticationCanceled") {
                "Bluetooth pairing was canceled.".to_string()
            } else if stderr.contains("AuthenticationRejected") {
                "Bluetooth pairing was rejected.".to_string()
            } else if stderr.contains("AuthenticationTimeout") {
                "Bluetooth pairing timed out.".to_string()
            } else if stderr.contains("AuthenticationFailed") {
                "Bluetooth pairing failed during authentication.".to_string()
            } else if stderr.contains("AlreadyExists") {
                "This Bluetooth device is already paired.".to_string()
            } else if stderr.contains("ConnectionAttemptFailed") {
                "Bluetooth pairing could not start because the device connection failed."
                    .to_string()
            } else {
                fallback.to_string()
            }
        }
        _ => friendly_bluetooth_error(err, fallback),
    }
}

fn friendly_power_error(err: &PowerServiceError, fallback: &str) -> String {
    match err {
        PowerServiceError::PermissionDenied { .. } => {
            "Administrator access is required to change this power setting.".to_string()
        }
        PowerServiceError::CommandFailed { command, .. } if *command == "powerprofilesctl" => {
            "The system power mode service is not available right now.".to_string()
        }
        PowerServiceError::CommandFailed { command, .. } if *command == "upower" => {
            "Battery information could not be refreshed right now.".to_string()
        }
        PowerServiceError::Parse { .. } | PowerServiceError::CommandFailed { .. } => {
            fallback.to_string()
        }
    }
}

pub(crate) fn bluetooth_device_label(device: &BluetoothDevice) -> String {
    device
        .alias
        .clone()
        .or_else(|| device.name.clone())
        .unwrap_or_else(|| device.address.clone())
}

pub(crate) fn bluetooth_device_state_summary(device: &BluetoothDevice) -> String {
    let mut flags = Vec::new();
    if device.connected {
        flags.push("connected");
    }
    if device.paired {
        flags.push("paired");
    }
    if device.trusted {
        flags.push("trusted");
    }
    if device.services_resolved {
        flags.push("services ready");
    }
    if flags.is_empty() {
        "state unknown".to_string()
    } else {
        flags.join(", ")
    }
}

fn bluetooth_connect_result_message(device: &BluetoothDevice) -> String {
    let label = bluetooth_device_label(device);

    if device.connected {
        return format!("Connected to {}.", label);
    }

    if !device.trusted {
        return format!(
            "{} is paired but not trusted yet. A generic Bluetooth connect may do nothing until trust or a specific service flow exists.",
            label
        );
    }

    if device.service_uuids.is_empty() {
        return format!(
            "{} is paired, but BlueZ is not reporting any connectable services for it right now.",
            label
        );
    }

    if device.services_resolved {
        return format!(
            "{} reported services, but no active connected profile was exposed. Phones often behave this way until a specific service like audio or file transfer is requested.",
            label
        );
    }

    format!(
        "Connect was requested for {}, but BlueZ did not report an active connected profile yet.",
        label
    )
}

impl DisplayInfo {
    pub fn refresh(&mut self) -> String {
        if self.mode == DisplayMode::PreviewActive {
            self.set_status(
                "Finish the active display preview first. Press a to accept or v to revert."
                    .to_string(),
            );
            return self.status.clone();
        }

        match self.service.detect_state() {
            Ok(state) => {
                let display_count = state.displays.len();
                self.selected_display = self.selected_display.min(display_count.saturating_sub(1));
                self.baseline = configs_from_display_state(&state);
                self.pending = self.baseline.clone();
                self.detected = Some(state);
                self.original_runtime = None;
                self.dialog = DisplayDialog::None;
                self.last_refresh = Some(Instant::now());
                self.set_status(format!(
                    "Loaded {display_count} connected display{}.",
                    if display_count == 1 { "" } else { "s" }
                ));
                self.status.clone()
            }
            Err(err) => {
                self.detected = None;
                self.baseline.clear();
                self.pending.clear();
                self.original_runtime = None;
                self.dialog = DisplayDialog::None;
                self.last_refresh = Some(Instant::now());
                self.set_status(format!("Display refresh failed: {err}"));
                self.status.clone()
            }
        }
    }

    pub fn next_display(&mut self) {
        if let Some(state) = &self.detected {
            if !state.displays.is_empty() {
                self.selected_display = (self.selected_display + 1) % state.displays.len();
            }
        }
    }

    pub fn prev_display(&mut self) {
        if let Some(state) = &self.detected {
            if !state.displays.is_empty() {
                if self.selected_display == 0 {
                    self.selected_display = state.displays.len().saturating_sub(1);
                } else {
                    self.selected_display -= 1;
                }
            }
        }
    }

    pub fn selected_display(&self) -> Option<&ManagedDisplay> {
        self.detected
            .as_ref()
            .and_then(|state| state.displays.get(self.selected_display))
    }

    pub fn selected_config(&self) -> Option<&DisplayConfig> {
        self.pending.get(self.selected_display)
    }

    pub fn last_refresh_label(&self) -> String {
        match self.last_refresh {
            Some(last_refresh) => format!("{}s ago", last_refresh.elapsed().as_secs()),
            None => "never".to_string(),
        }
    }

    pub fn dirty(&self) -> bool {
        self.pending != self.baseline
    }

    pub fn resolution_choices(&self) -> Vec<ResolutionChoice> {
        let Some(display) = self.selected_display() else {
            return Vec::new();
        };

        let mut choices = Vec::<ResolutionChoice>::new();
        for mode in &display.available_modes {
            if let Some(existing) = choices
                .iter_mut()
                .find(|choice| choice.width == mode.width && choice.height == mode.height)
            {
                existing.is_current |= mode.is_current;
                existing.is_preferred |= mode.is_preferred;
            } else {
                choices.push(ResolutionChoice {
                    width: mode.width,
                    height: mode.height,
                    is_current: mode.is_current,
                    is_preferred: mode.is_preferred,
                });
            }
        }
        choices.sort_by(|a, b| (a.width, a.height).cmp(&(b.width, b.height)));
        choices
    }

    pub fn has_multiple_resolution_choices(&self) -> bool {
        self.resolution_choices().len() > 1
    }

    pub fn has_multiple_refresh_choices(&self) -> bool {
        self.refresh_choices().len() > 1
    }

    pub fn refresh_choices(&self) -> Vec<aios_display_tool::model::DisplayMode> {
        let Some(display) = self.selected_display() else {
            return Vec::new();
        };
        let Some(config) = self.selected_config() else {
            return Vec::new();
        };

        let current_mode = selected_mode_for_config(display, config);
        let Some((width, height)) = current_mode.map(|mode| (mode.width, mode.height)) else {
            return Vec::new();
        };

        let mut choices = display
            .available_modes
            .iter()
            .filter(|mode| mode.width == width && mode.height == height)
            .cloned()
            .collect::<Vec<_>>();
        choices.sort_by(|a, b| {
            a.refresh_hz
                .partial_cmp(&b.refresh_hz)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        choices
    }

    pub fn scale_choices(&self) -> Vec<f32> {
        let Some(display) = self.selected_display() else {
            return Vec::new();
        };
        let Some(config) = self.selected_config() else {
            return Vec::new();
        };

        scale_options_for_display(display, config.scale)
    }

    pub fn selected_display_name(&self) -> String {
        self.selected_display()
            .map(|display| display.label.clone())
            .unwrap_or_else(|| "none".to_string())
    }

    pub fn enabled_count(&self) -> usize {
        self.pending.iter().filter(|config| config.enabled).count()
    }

    pub fn toggle_selected_enabled(&mut self) -> String {
        let selected_name = self.selected_display_name();
        let enabled_count = self.enabled_count();
        let selected_display = self.selected_display().cloned();
        let Some(config) = self.pending.get_mut(self.selected_display) else {
            self.set_status("No display selected.".to_string());
            return self.status.clone();
        };

        if config.enabled && enabled_count <= 1 {
            self.set_status(
                "Refusing to disable the last enabled display. Keep one display live for safety."
                    .to_string(),
            );
            return self.status.clone();
        }

        config.enabled = !config.enabled;
        if config.enabled && config.mode.is_none() {
            if let Some(display) = selected_display {
                config.mode = display.current_mode.as_ref().map(|mode| mode.id.clone());
                if config.position.is_none() {
                    config.position = display.position;
                }
                if config.scale.is_none() {
                    config.scale = display.scale;
                }
            }
        }
        if !config.enabled {
            config.primary = false;
        }
        let enabled_label = if config.enabled {
            "enabled"
        } else {
            "disabled"
        };

        self.set_status(format!(
            "\"{selected_name}\" marked {enabled_label}. Press Enter to preview the change."
        ));
        self.status.clone()
    }

    pub fn open_scale_picker(&mut self) -> String {
        let Some(display) = self.selected_display().cloned() else {
            self.set_status("No display selected.".to_string());
            return self.status.clone();
        };
        let Some(config) = self.pending.get(self.selected_display) else {
            self.set_status("No display config selected.".to_string());
            return self.status.clone();
        };

        if !config.enabled {
            self.set_status(format!(
                "\"{}\" is disabled. Enable it before changing scale.",
                display.label
            ));
            return self.status.clone();
        }

        let scale_options = scale_options_for_display(&display, config.scale);
        let current_scale = config.scale.or(display.scale).unwrap_or(1.0);
        let current_index = scale_options
            .iter()
            .position(|scale| (*scale - current_scale).abs() < 0.01)
            .unwrap_or(0);
        self.dialog = DisplayDialog::ScalePicker {
            selected: current_index,
        };
        self.set_status(format!(
            "Scale picker open for \"{}\". Choose a scale, then press Enter.",
            display.label
        ));
        self.status.clone()
    }

    pub fn open_resolution_picker(&mut self) -> String {
        if self.mode == DisplayMode::PreviewActive {
            self.set_status(
                "Finish the live display preview first. Press A to accept or V to revert."
                    .to_string(),
            );
            return self.status.clone();
        }

        let choices = self.resolution_choices();
        if choices.is_empty() {
            self.set_status(
                "No display resolutions reported for the selected display.".to_string(),
            );
            return self.status.clone();
        }

        if choices.len() == 1 {
            let only = choices[0];
            self.set_status(format!(
                "This display exposes one native resolution: {} x {}. Refresh and scale remain adjustable.",
                only.width, only.height
            ));
            return self.status.clone();
        }

        let selected_index = self
            .selected_config()
            .and_then(|config| {
                self.selected_display().and_then(|display| {
                    selected_mode_for_config(display, config).and_then(|mode| {
                        choices.iter().position(|choice| {
                            choice.width == mode.width && choice.height == mode.height
                        })
                    })
                })
            })
            .unwrap_or(0);

        self.dialog = DisplayDialog::ResolutionPicker {
            selected: selected_index,
        };
        self.set_status(
            "Resolution picker open. Preferred/native and current resolutions are marked."
                .to_string(),
        );
        self.status.clone()
    }

    pub fn open_refresh_picker(&mut self) -> String {
        if self.mode == DisplayMode::PreviewActive {
            self.set_status(
                "Finish the live display preview first. Press A to accept or V to revert."
                    .to_string(),
            );
            return self.status.clone();
        }

        let choices = self.refresh_choices();
        if choices.is_empty() {
            self.set_status(
                "No refresh rates reported for the selected resolution on this display."
                    .to_string(),
            );
            return self.status.clone();
        }

        let selected_index = self
            .selected_config()
            .and_then(|config| {
                choices
                    .iter()
                    .position(|mode| Some(mode.id.as_str()) == config.mode.as_deref())
            })
            .unwrap_or(0);

        self.dialog = DisplayDialog::RefreshPicker {
            selected: selected_index,
        };
        self.set_status(
            "Refresh picker open. Only refresh rates valid for the selected resolution are shown."
                .to_string(),
        );
        self.status.clone()
    }

    pub fn close_dialog(&mut self) -> String {
        self.dialog = DisplayDialog::None;
        self.set_status("Display picker closed.".to_string());
        self.status.clone()
    }

    pub fn next_dialog_option(&mut self) {
        match self.dialog {
            DisplayDialog::ResolutionPicker { selected } => {
                let len = self.resolution_choices().len();
                if len > 0 {
                    self.dialog = DisplayDialog::ResolutionPicker {
                        selected: (selected + 1) % len,
                    };
                }
            }
            DisplayDialog::RefreshPicker { selected } => {
                let len = self.refresh_choices().len();
                if len > 0 {
                    self.dialog = DisplayDialog::RefreshPicker {
                        selected: (selected + 1) % len,
                    };
                }
            }
            DisplayDialog::ScalePicker { selected } => {
                let len = self.scale_choices().len();
                if len > 0 {
                    self.dialog = DisplayDialog::ScalePicker {
                        selected: (selected + 1) % len,
                    };
                }
            }
            DisplayDialog::None => {}
        }
    }

    pub fn prev_dialog_option(&mut self) {
        match self.dialog {
            DisplayDialog::ResolutionPicker { selected } => {
                let len = self.resolution_choices().len();
                if len > 0 {
                    self.dialog = DisplayDialog::ResolutionPicker {
                        selected: if selected == 0 { len - 1 } else { selected - 1 },
                    };
                }
            }
            DisplayDialog::RefreshPicker { selected } => {
                let len = self.refresh_choices().len();
                if len > 0 {
                    self.dialog = DisplayDialog::RefreshPicker {
                        selected: if selected == 0 { len - 1 } else { selected - 1 },
                    };
                }
            }
            DisplayDialog::ScalePicker { selected } => {
                let len = self.scale_choices().len();
                if len > 0 {
                    self.dialog = DisplayDialog::ScalePicker {
                        selected: if selected == 0 { len - 1 } else { selected - 1 },
                    };
                }
            }
            DisplayDialog::None => {}
        }
    }

    pub fn confirm_dialog_selection(&mut self) -> String {
        match self.dialog {
            DisplayDialog::ResolutionPicker { selected } => self.apply_resolution_choice(selected),
            DisplayDialog::RefreshPicker { selected } => self.apply_refresh_choice(selected),
            DisplayDialog::ScalePicker { selected } => self.apply_scale_choice(selected),
            DisplayDialog::None => String::new(),
        }
    }

    fn apply_resolution_choice(&mut self, selected: usize) -> String {
        let Some(display) = self.selected_display().cloned() else {
            self.set_status("No display selected.".to_string());
            return self.status.clone();
        };
        let choices = self.resolution_choices();
        let Some(choice) = choices.get(selected).copied() else {
            self.set_status("Selected resolution was not available.".to_string());
            return self.status.clone();
        };
        let Some(config) = self.pending.get_mut(self.selected_display) else {
            self.set_status("No display config selected.".to_string());
            return self.status.clone();
        };

        if !config.enabled {
            self.set_status(format!(
                "\"{}\" is disabled. Enable it before changing resolution.",
                display.label
            ));
            return self.status.clone();
        }

        let current_refresh =
            selected_mode_for_config(&display, config).map(|mode| mode.refresh_hz);
        let target_mode = display
            .available_modes
            .iter()
            .filter(|mode| mode.width == choice.width && mode.height == choice.height)
            .find(|mode| {
                current_refresh
                    .map(|hz| (mode.refresh_hz - hz).abs() < 0.01)
                    .unwrap_or(false)
            })
            .or_else(|| {
                display.available_modes.iter().find(|mode| {
                    mode.width == choice.width && mode.height == choice.height && mode.is_preferred
                })
            })
            .or_else(|| {
                display.available_modes.iter().find(|mode| {
                    mode.width == choice.width && mode.height == choice.height && mode.is_current
                })
            })
            .or_else(|| {
                display
                    .available_modes
                    .iter()
                    .find(|mode| mode.width == choice.width && mode.height == choice.height)
            });

        let Some(target_mode) = target_mode else {
            self.set_status("No mode matched that resolution.".to_string());
            return self.status.clone();
        };

        config.mode = Some(target_mode.id.clone());
        self.dialog = DisplayDialog::None;
        self.set_status(format!(
            "\"{}\" staged for {} x {} @ {:.2} Hz. Press Enter to preview.",
            display.label, target_mode.width, target_mode.height, target_mode.refresh_hz
        ));
        self.status.clone()
    }

    fn apply_refresh_choice(&mut self, selected: usize) -> String {
        let Some(display) = self.selected_display().cloned() else {
            self.set_status("No display selected.".to_string());
            return self.status.clone();
        };
        let choices = self.refresh_choices();
        let Some(choice) = choices.get(selected).cloned() else {
            self.set_status("Selected refresh rate was not available.".to_string());
            return self.status.clone();
        };
        let Some(config) = self.pending.get_mut(self.selected_display) else {
            self.set_status("No display config selected.".to_string());
            return self.status.clone();
        };

        if !config.enabled {
            self.set_status(format!(
                "\"{}\" is disabled. Enable it before changing refresh rate.",
                display.label
            ));
            return self.status.clone();
        }

        config.mode = Some(choice.id.clone());
        self.dialog = DisplayDialog::None;
        self.set_status(format!(
            "\"{}\" staged for {} x {} @ {:.2} Hz. Press Enter to preview.",
            display.label, choice.width, choice.height, choice.refresh_hz
        ));
        self.status.clone()
    }

    fn apply_scale_choice(&mut self, selected: usize) -> String {
        let Some(display) = self.selected_display().cloned() else {
            self.set_status("No display selected.".to_string());
            return self.status.clone();
        };
        let choices = self.scale_choices();
        let Some(choice) = choices.get(selected).copied() else {
            self.set_status("Selected scale was not available.".to_string());
            return self.status.clone();
        };
        let Some(config) = self.pending.get_mut(self.selected_display) else {
            self.set_status("No display config selected.".to_string());
            return self.status.clone();
        };

        if !config.enabled {
            self.set_status(format!(
                "\"{}\" is disabled. Enable it before changing scale.",
                display.label
            ));
            return self.status.clone();
        }

        config.scale = Some(choice);
        self.dialog = DisplayDialog::None;
        self.set_status(format!(
            "\"{}\" staged for scale {:.2}. Press Enter to preview.",
            display.label, choice
        ));
        self.status.clone()
    }

    pub fn preview_pending(&mut self) -> String {
        if self.mode == DisplayMode::PreviewActive {
            self.set_status(
                "Display preview is already live. Press a to accept or v to revert.".to_string(),
            );
            return self.status.clone();
        }

        if !self.dirty() {
            self.set_status("No staged display changes to preview.".to_string());
            return self.status.clone();
        }

        let runtime_snapshot = match self.service.snapshot_runtime() {
            Ok(snapshot) => snapshot,
            Err(err) => {
                self.set_status(format!(
                    "Could not snapshot the current display runtime: {err}"
                ));
                return self.status.clone();
            }
        };

        match self.service.apply_runtime(&self.pending) {
            Ok(()) => {
                self.original_runtime = Some(runtime_snapshot);
                self.mode = DisplayMode::PreviewActive;
                self.set_status(
                    "Display preview applied live. Press a to persist or v to revert.".to_string(),
                );
                self.status.clone()
            }
            Err(err) => {
                self.set_status(format!("Display preview failed: {err}"));
                self.status.clone()
            }
        }
    }

    pub fn accept_preview(&mut self) -> String {
        if self.mode != DisplayMode::PreviewActive {
            self.set_status(
                "No live display preview to accept. Stage changes, then press Enter first."
                    .to_string(),
            );
            return self.status.clone();
        }

        match self
            .service
            .persist_layout(&self.config_path, &self.pending)
        {
            Ok(()) => {
                self.mode = DisplayMode::Browse;
                self.original_runtime = None;
                let status = format!(
                    "Display preview accepted and persisted to {}.",
                    self.config_path.display()
                );
                self.refresh();
                self.set_status(status);
                self.status.clone()
            }
            Err(err) => {
                self.set_status(format!(
                    "Display preview is still live, but persisting the layout failed: {err}"
                ));
                self.status.clone()
            }
        }
    }

    pub fn revert_preview(&mut self) -> String {
        if self.mode != DisplayMode::PreviewActive {
            self.pending = self.baseline.clone();
            self.set_status("No live display preview to revert.".to_string());
            return self.status.clone();
        }

        let Some(original_runtime) = self.original_runtime.clone() else {
            self.mode = DisplayMode::Browse;
            self.pending = self.baseline.clone();
            self.set_status(
                "Display preview state was missing its runtime snapshot. Staged changes were reset."
                    .to_string(),
            );
            return self.status.clone();
        };

        match self.service.apply_runtime(&original_runtime) {
            Ok(()) => {
                self.mode = DisplayMode::Browse;
                self.original_runtime = None;
                self.pending = self.baseline.clone();
                self.set_status(
                    "Display preview reverted to the previous runtime state.".to_string(),
                );
                self.status.clone()
            }
            Err(err) => {
                self.set_status(format!("Display revert failed: {err}"));
                self.status.clone()
            }
        }
    }

    pub fn set_status(&mut self, status: String) {
        self.status = status;
    }
}

fn configs_from_display_state(state: &DisplayState) -> Vec<DisplayConfig> {
    state
        .displays
        .iter()
        .map(|display| DisplayConfig {
            name: display.name.clone(),
            enabled: display.is_enabled,
            mode: display.current_mode.as_ref().map(|mode| mode.id.clone()),
            position: display.position,
            scale: display.scale,
            primary: false,
        })
        .collect()
}

fn scale_options_for_display(display: &ManagedDisplay, staged_scale: Option<f32>) -> Vec<f32> {
    let mut options = vec![1.0, 1.25, 1.5, 1.75, 2.0];
    if let Some(scale) = display.scale {
        if !options.iter().any(|item| (*item - scale).abs() < 0.01) {
            options.push(scale);
        }
    }
    if let Some(scale) = staged_scale {
        if !options.iter().any(|item| (*item - scale).abs() < 0.01) {
            options.push(scale);
        }
    }
    options.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    options.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    options
}

fn selected_mode_for_config<'a>(
    display: &'a ManagedDisplay,
    config: &'a DisplayConfig,
) -> Option<&'a aios_display_tool::model::DisplayMode> {
    config
        .mode
        .as_ref()
        .and_then(|mode_id| {
            display
                .available_modes
                .iter()
                .find(|mode| &mode.id == mode_id)
        })
        .or(display.current_mode.as_ref())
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

impl WifiInfo {
    pub fn active_network(&self) -> Option<&Network> {
        self.networks.iter().find(|network| network.active)
    }

    pub fn selected_network(&self) -> Option<&Network> {
        self.networks.get(self.selected_network)
    }

    pub fn last_scan_label(&self) -> String {
        match self.last_scan {
            Some(last_scan) => format!("{}s ago", last_scan.elapsed().as_secs()),
            None => "never".to_string(),
        }
    }

    pub fn scan(&mut self) -> String {
        match self.service.scan_networks() {
            Ok(networks) => {
                self.replace_networks(networks, None);
                self.last_scan = Some(Instant::now());
                if self.networks.is_empty() {
                    self.set_status("No WiFi networks found.".to_string());
                } else {
                    let active_note = self
                        .active_network()
                        .map(|network| format!(" Active: {}.", network.ssid))
                        .unwrap_or_default();
                    self.set_status(format!(
                        "Found {} WiFi networks.{}",
                        self.networks.len(),
                        active_note
                    ));
                }
                self.status.clone()
            }
            Err(err) => {
                self.networks.clear();
                self.selected_network = 0;
                self.last_scan = Some(Instant::now());
                self.set_status(format!("WiFi scan failed: {err}"));
                self.status.clone()
            }
        }
    }

    pub fn next_network(&mut self) {
        if !self.networks.is_empty() {
            self.selected_network = (self.selected_network + 1) % self.networks.len();
        }
    }

    pub fn prev_network(&mut self) {
        if !self.networks.is_empty() {
            if self.selected_network == 0 {
                self.selected_network = self.networks.len().saturating_sub(1);
            } else {
                self.selected_network -= 1;
            }
        }
    }

    pub fn begin_connect(&mut self) -> String {
        let Some(network) = self.selected_network().cloned() else {
            self.set_status("No WiFi network selected.".to_string());
            return self.status.clone();
        };
        if network.ssid.trim().is_empty() {
            self.set_status("Cannot connect to an empty/hidden SSID.".to_string());
            return self.status.clone();
        }
        if network.active {
            self.set_status(format!(
                "\"{}\" is already the active WiFi network.",
                network.ssid
            ));
            return self.status.clone();
        }

        if network.saved_connection.is_some() {
            self.set_status(format!(
                "Reconnecting to saved network \"{}\" without requesting the password again.",
                network.ssid
            ));
            let status = self.connect_network(&network, None);
            if !status.starts_with("Connected to ")
                && network.secure
                && should_prompt_for_saved_network_password(&status)
            {
                self.mode = WifiMode::PasswordPrompt;
                self.password_buffer.clear();
                self.target_network = Some(network.clone());
                self.set_status(format!(
                    "Saved reconnect failed for \"{}\". Enter the password to repair or reconnect.",
                    network.ssid
                ));
            }
            return self.status.clone();
        }

        if network.secure {
            self.mode = WifiMode::PasswordPrompt;
            self.password_buffer.clear();
            self.target_network = Some(network.clone());
            self.set_status(format!(
                "Password entry active for \"{}\". Type the password, then press Enter.",
                network.ssid
            ));
            return self.status.clone();
        }
        self.connect_network(&network, None)
    }

    pub fn submit_password(&mut self) -> String {
        let Some(network) = self.target_network.clone() else {
            self.mode = WifiMode::Browse;
            self.set_status("No WiFi target selected.".to_string());
            return self.status.clone();
        };
        if self.password_buffer.is_empty() {
            self.mode = WifiMode::Browse;
            self.target_network = None;
            self.set_status("Password input cancelled.".to_string());
            return self.status.clone();
        }
        let password = self.password_buffer.clone();
        self.mode = WifiMode::Browse;
        self.password_buffer.clear();
        self.target_network = None;
        self.connect_network(&network, Some(&password))
    }

    pub fn cancel_password(&mut self) -> String {
        self.mode = WifiMode::Browse;
        self.password_buffer.clear();
        self.target_network = None;
        self.set_status("WiFi password input cancelled.".to_string());
        self.status.clone()
    }

    pub fn disconnect_selected(&mut self) -> String {
        let Some(network) = self.selected_network().cloned() else {
            self.set_status("No WiFi network selected.".to_string());
            return self.status.clone();
        };
        match self.service.disconnect(&network) {
            Ok(()) => {
                self.refresh_after_action(
                    format!("Disconnected from \"{}\".", network.ssid),
                    Some(network.ssid.as_str()),
                );
                self.status.clone()
            }
            Err(err) => {
                self.set_status(format!("Disconnect failed for \"{}\": {err}", network.ssid));
                self.status.clone()
            }
        }
    }

    pub fn forget_selected(&mut self) -> String {
        let Some(network) = self.selected_network().cloned() else {
            self.set_status("No WiFi network selected.".to_string());
            return self.status.clone();
        };
        match self.service.forget(&network) {
            Ok(()) => {
                self.refresh_after_action(
                    format!("Forgot saved WiFi network \"{}\".", network.ssid),
                    Some(network.ssid.as_str()),
                );
                self.status.clone()
            }
            Err(err) => {
                self.set_status(format!("Forget failed for \"{}\": {err}", network.ssid));
                self.status.clone()
            }
        }
    }

    fn connect_network(&mut self, network: &Network, password: Option<&str>) -> String {
        match self.service.connect(network, password) {
            Ok(()) => {
                self.refresh_after_action(
                    format!(
                        "Connected to \"{}\". Active network verified.",
                        network.ssid
                    ),
                    Some(network.ssid.as_str()),
                );
                self.status.clone()
            }
            Err(err) => {
                self.set_status(format!("Connect failed for \"{}\": {err}", network.ssid));
                self.status.clone()
            }
        }
    }

    pub fn selected_network_name(&self) -> String {
        self.selected_network()
            .map(|network| network.ssid.clone())
            .unwrap_or_else(|| "none".to_string())
    }

    pub fn selected_network_saved_label(&self) -> &'static str {
        self.selected_network()
            .map(saved_label)
            .unwrap_or("unknown")
    }

    pub fn masked_password(&self) -> String {
        "*".repeat(self.password_buffer.chars().count())
    }

    pub fn set_status(&mut self, status: String) {
        self.status = status;
    }

    fn refresh_after_action(&mut self, message: String, preferred_ssid: Option<&str>) {
        match self.service.scan_networks() {
            Ok(networks) => {
                self.replace_networks(networks, preferred_ssid);
                self.last_scan = Some(Instant::now());
                let active_summary = self
                    .active_network()
                    .map(|network| format!(" Active: {}.", network.ssid))
                    .unwrap_or_else(|| " No active WiFi network.".to_string());
                self.set_status(format!("{message}{active_summary}"));
            }
            Err(err) => {
                self.last_scan = Some(Instant::now());
                self.set_status(format!("{message} Refresh failed: {err}"));
            }
        }
    }

    fn replace_networks(&mut self, networks: Vec<Network>, preferred_ssid: Option<&str>) {
        self.networks = networks;
        self.selected_network = 0;

        if let Some(ssid) = preferred_ssid {
            if let Some(index) = self
                .networks
                .iter()
                .position(|network| network.ssid == ssid)
            {
                self.selected_network = index;
                return;
            }
        }

        if let Some(index) = self.networks.iter().position(|network| network.active) {
            self.selected_network = index;
        }
    }
}

fn saved_label(network: &Network) -> &'static str {
    if network.saved_connection.is_some() {
        "known"
    } else {
        "new"
    }
}

fn should_prompt_for_saved_network_password(status: &str) -> bool {
    let lowered = status.to_lowercase();
    lowered.contains("password")
        || lowered.contains("key-mgmt")
        || lowered.contains("security")
        || lowered.contains("secret")
        || lowered.contains("credentials")
        || lowered.contains("authentication")
}

impl AboutInfo {
    pub fn collect() -> Self {
        Self {
            hostname: hostname(),
            machine_model: machine_model(),
            cpu: cpu_summary(),
            ram: memory_summary(),
            storage: storage_summary(),
            gpu: gpu_summary(),
            kernel: kernel_summary(),
            distro_session: distro_session_summary(),
            uptime: uptime_summary(),
            battery: battery_summary(),
            network: network_summary(),
        }
    }
}

fn hostname() -> String {
    read_trimmed("/etc/hostname")
        .or_else(|| command_output("hostname", &[]))
        .unwrap_or_else(|| "Unknown host".to_string())
}

fn machine_model() -> String {
    let vendor = read_trimmed("/sys/devices/virtual/dmi/id/sys_vendor");
    let product = read_trimmed("/sys/devices/virtual/dmi/id/product_name")
        .or_else(|| read_trimmed("/sys/firmware/devicetree/base/model"));
    match (vendor, product) {
        (Some(v), Some(p)) if !v.is_empty() && !p.is_empty() && !p.starts_with(&v) => {
            format!("{v} {p}")
        }
        (_, Some(p)) if !p.is_empty() => p,
        (Some(v), _) if !v.is_empty() => v,
        _ => "Unknown machine".to_string(),
    }
}

fn cpu_summary() -> String {
    let cpuinfo = fs::read_to_string("/proc/cpuinfo").ok();
    let mut model = None;
    let mut count = 0usize;
    if let Some(cpuinfo) = cpuinfo {
        for line in cpuinfo.lines() {
            if model.is_none() && line.starts_with("model name") {
                model = line.split(':').nth(1).map(|part| part.trim().to_string());
            }
            if line.starts_with("processor") {
                count += 1;
            }
        }
    }

    match (model, count) {
        (Some(model), count) if count > 1 => format!("{model} ({count} threads)"),
        (Some(model), _) => model,
        _ => "Unknown CPU".to_string(),
    }
}

fn memory_summary() -> String {
    let meminfo = fs::read_to_string("/proc/meminfo").ok();
    if let Some(meminfo) = meminfo {
        for line in meminfo.lines() {
            if line.starts_with("MemTotal:") {
                if let Some(value) = line.split_whitespace().nth(1) {
                    if let Ok(kib) = value.parse::<u64>() {
                        let gib = kib as f64 / 1024.0 / 1024.0;
                        return format!("{gib:.1} GiB total");
                    }
                }
            }
        }
    }
    "Unknown memory".to_string()
}

fn storage_summary() -> String {
    let Some(output) = command_output("df", &["-h", "/"]) else {
        return "Storage summary unavailable".to_string();
    };
    let mut lines = output.lines();
    let _ = lines.next();
    let Some(line) = lines.next() else {
        return "Storage summary unavailable".to_string();
    };
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() < 6 {
        return "Storage summary unavailable".to_string();
    }
    format!(
        "{} total • {} used • {} free • {}",
        cols[1], cols[2], cols[3], cols[4]
    )
}

fn gpu_summary() -> String {
    let Some(output) = command_output("lspci", &[]) else {
        return "GPU detection unavailable".to_string();
    };
    for line in output.lines() {
        if line.contains("VGA compatible controller")
            || line.contains("3D controller")
            || line.contains("Display controller")
        {
            if let Some((_, rest)) = line.split_once(": ") {
                return rest.trim().to_string();
            }
            return line.trim().to_string();
        }
    }
    "No dedicated GPU entry detected".to_string()
}

fn kernel_summary() -> String {
    command_output("uname", &["-r"]).unwrap_or_else(|| "Unknown kernel".to_string())
}

fn distro_session_summary() -> String {
    let distro = os_release_pretty_name().unwrap_or_else(|| "Unknown distro".to_string());
    let session = env::var("XDG_CURRENT_DESKTOP")
        .ok()
        .or_else(|| env::var("XDG_SESSION_DESKTOP").ok())
        .or_else(|| env::var("DESKTOP_SESSION").ok())
        .unwrap_or_else(|| "Unknown session".to_string());
    format!("{distro} • {session}")
}

fn uptime_summary() -> String {
    let Ok(uptime) = fs::read_to_string("/proc/uptime") else {
        return "Unknown uptime".to_string();
    };
    let Some(seconds) = uptime.split_whitespace().next() else {
        return "Unknown uptime".to_string();
    };
    let Ok(total_seconds) = seconds.parse::<f64>() else {
        return "Unknown uptime".to_string();
    };
    format_duration(total_seconds as u64)
}

fn battery_summary() -> String {
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return "No battery detected".to_string();
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("BAT") {
            continue;
        }
        let capacity = read_trimmed(path.join("capacity"));
        let status = read_trimmed(path.join("status"));
        return match (capacity, status) {
            (Some(cap), Some(status)) => format!("{status} • {cap}%"),
            (Some(cap), None) => format!("{cap}%"),
            _ => "Battery present".to_string(),
        };
    }
    "No battery detected".to_string()
}

fn current_profile_index(state: &PowerState) -> Option<usize> {
    state
        .available_profiles
        .iter()
        .position(|option| option.is_active)
        .or_else(|| {
            state.current_profile.as_ref().and_then(|current| {
                state
                    .available_profiles
                    .iter()
                    .position(|option| &option.profile == current)
            })
        })
}

pub(crate) fn battery_state_label(state: &BatteryState) -> String {
    match state {
        BatteryState::Charging => "Charging".to_string(),
        BatteryState::Discharging => "Using battery".to_string(),
        BatteryState::Empty => "Battery empty".to_string(),
        BatteryState::FullyCharged => "Fully charged".to_string(),
        BatteryState::PendingCharge => "Not charging yet".to_string(),
        BatteryState::PendingDischarge => "Still on external power".to_string(),
        BatteryState::Unknown(value) => value.clone(),
    }
}

pub(crate) fn power_profile_label(profile: &PowerProfile) -> String {
    match profile {
        PowerProfile::PowerSaver => "Power Saver".to_string(),
        PowerProfile::Balanced => "Balanced".to_string(),
        PowerProfile::Performance => "Performance".to_string(),
        PowerProfile::Unknown(value) => value.clone(),
    }
}

fn format_remaining(duration: std::time::Duration) -> String {
    let total_seconds = duration.as_secs();
    let days = total_seconds / 86_400;
    let hours = (total_seconds % 86_400) / 3_600;
    let minutes = (total_seconds % 3_600) / 60;

    if days > 0 {
        format!("{days}d {hours}h remaining")
    } else if hours > 0 {
        format!("{hours}h {minutes}m remaining")
    } else {
        format!("{minutes}m remaining")
    }
}

fn network_summary() -> String {
    let iface = command_output("ip", &["route", "show", "default"])
        .and_then(|output| {
            let cols: Vec<&str> = output.split_whitespace().collect();
            cols.windows(2)
                .find(|window| window[0] == "dev")
                .map(|window| window[1].to_string())
        })
        .or_else(primary_non_loopback_interface);
    let addr = command_output("hostname", &["-I"]).and_then(|output| {
        output
            .split_whitespace()
            .next()
            .map(|part| part.to_string())
    });

    match (iface, addr) {
        (Some(iface), Some(addr)) => format!("{iface} • {addr}"),
        (Some(iface), None) => iface,
        (None, Some(addr)) => addr,
        _ => "No active network summary".to_string(),
    }
}

fn primary_non_loopback_interface() -> Option<String> {
    let entries = fs::read_dir("/sys/class/net").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name != "lo" {
            return Some(name);
        }
    }
    None
}

fn os_release_pretty_name() -> Option<String> {
    let data = fs::read_to_string("/etc/os-release").ok()?;
    for line in data.lines() {
        if let Some(value) = line.strip_prefix("PRETTY_NAME=") {
            return Some(trim_shell_quotes(value));
        }
    }
    None
}

fn trim_shell_quotes(value: &str) -> String {
    value.trim_matches('"').trim_matches('\'').to_string()
}

fn read_trimmed(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|value| value.replace('\0', "").trim().to_string())
        .filter(|value| !value.is_empty())
}

fn command_output(cmd: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(cmd).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if stdout.is_empty() {
        None
    } else {
        Some(stdout)
    }
}

fn format_duration(total_seconds: u64) -> String {
    let days = total_seconds / 86_400;
    let hours = (total_seconds % 86_400) / 3_600;
    let minutes = (total_seconds % 3_600) / 60;
    if days > 0 {
        format!("{days}d {hours}h {minutes}m")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}
