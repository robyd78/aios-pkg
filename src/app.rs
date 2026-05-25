use std::collections::HashSet;
use std::io::Write;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc,
    thread,
};

use crate::{
    appimage,
    deb::{read_deb_metadata, simulate_install, DebMetadata},
    desktop,
    features::aisa::AisaState,
    features::apps::AppsState,
    features::installer::workflow,
    features::installer::{Backend, InstallerState, PendingInstall},
    features::repos::workflow as repos_workflow,
    features::repos::{RepoAction, ReposState},
    features::settings::SettingsState,
    features::shortcuts::ShortcutsState,
    features::updates::workflow as updates_workflow,
    features::updates::{UpdateAction, UpdatesState},
    features::usb::UsbState,
    features::wayfire_settings::WayfireSettingsState,
    flatpak,
    hub::events::AppEvent,
    hub::router::TopTab,
    hub::shell::ShellState,
    install::run_sudo_command_stream,
    model::{
        install_profile::{InstallProfile, InstallSource},
        installed_app::{BackendMeta, InstalledApp, RecordTrust, UninstallMode, UpdateStrategy},
        installed_db::InstalledDb,
        ppa_db::PpaDb,
    },
    services::{
        commands::CommandEvent,
        launcher::{
            desktop_entry_nodisplay, is_aios_launcher_path, migrate_legacy_launcher,
            set_desktop_entry_nodisplay,
        },
    },
    tarball,
    ui::spinner::Spinner,
    wine::{self, WineConfig, WineInstallStatus},
};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiMode {
    PackagePrompt, // waiting for a package name (apt mode)
    Info,
    SudoPrompt,
    Installing,
    UninstallChoice,
    LauncherPrompt,
    FilePicker,
    InstalledListLoading,
    InstalledList,
    Updating,
    ReposOverview,
    ReposList,
    ReposAddPrompt,
    ReposRemoveConfirm,
    ExitConfirm,
    UpdatesConfirmAll,
    UpdatesList,
    Done,
    Updates,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    Nav,
    Insert,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SudoAction {
    Install,
    Uninstall,
    RepoAdd,
    RepoRemove,
    UpdateCheck,
    UpdateAll,
    UpdateOne,
}

#[derive(Debug, Clone)]
pub struct SearchResult {
    pub name: String,
    pub description: String,
    pub score: i32,
}

#[derive(Debug, Clone)]
pub struct FilePickerEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

pub fn append_debug_log(msg: &str) {
    let Ok(mut file) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("/tmp/aios-pkg-debug.log")
    else {
        return;
    };
    let _ = writeln!(file, "{msg}");
}

#[derive(Debug)]
pub struct App {
    pub backend: Backend,

    // Source mode
    pub file: Option<PathBuf>, // Some(path) => file mode, None => apt-by-name mode
    pub installer: InstallerState,

    // Metadata / state
    pub meta: DebMetadata,
    pub logs: String,
    pub output_lines: Vec<String>,
    pub output_scroll: usize,
    pub output_auto_scroll: bool,
    pub output_view_height: usize,
    pub output_max_scroll: usize,
    pub status: String,
    pub mode: UiMode,
    pub shell: ShellState,
    pub last_install_mode: UiMode,
    pub input_mode: InputMode,
    pub pending_select_app_id: Option<String>,
    pub post_install_success: bool,
    pub install_completed: bool,
    pub search_active: bool,
    pub search_query: String,
    pub search_results: Vec<SearchResult>,
    pub search_selected: usize,
    pub search_scroll: usize,
    pub search_last_query: Option<String>,
    pub install_task: Option<Receiver<CommandEvent>>,
    pub uninstall_task: Option<Receiver<CommandEvent>>,
    pub repo_task: Option<Receiver<CommandEvent>>,
    pub update_task: Option<Receiver<CommandEvent>>,
    events: AppEventQueue,
    pub repos: ReposState,
    pub updates: UpdatesState,
    pub settings: SettingsState,
    pub shortcuts: ShortcutsState,
    pub wayfire_settings: WayfireSettingsState,
    pub aisa: AisaState,
    pub usb: UsbState,
    pub install_packages_before: Option<HashSet<String>>,
    pub install_spinner: Spinner,
    pub phase_label: Option<String>,
    pub phase_percent: Option<u8>,
    pub derived_phase_percent: Option<u8>,
    pub install_total_ops: Option<u32>,
    pub remove_total_ops: Option<u32>,
    pub unpack_done: u32,
    pub setup_done: u32,
    pub remove_done: u32,
    pub triggers_done: u32,
    pub file_picker_dir: PathBuf,
    pub file_picker_entries: Vec<FilePickerEntry>,
    pub file_picker_index: usize,
    pub file_picker_scroll: usize,
    pub file_picker_error: Option<String>,
    pub file_picker_return_mode: UiMode,
    pub exit_return_mode: UiMode,
    // sudo prompt state (for deb/apt)
    pub sudo_buffer: String,
    pub sudo_error: Option<String>,
    pub sudo_action: SudoAction,
    pub last_success: Option<bool>,
    pub install_in_progress: bool,
    pub uninstall_in_progress: bool,
    pub apps: AppsState,
    pub uninstall_choice_index: usize,
    pub uninstall_mode: UninstallMode,
}

#[derive(Debug)]
struct AppEventQueue {
    tx: Sender<AppEvent>,
    rx: Receiver<AppEvent>,
}

impl AppEventQueue {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self { tx, rx }
    }
}

impl App {
    pub(crate) fn installer_workflow_stage(&self) -> Option<workflow::WorkflowStage> {
        workflow::current_stage(self.mode, self.backend, &self.installer)
    }

    pub(crate) fn updates_workflow_stage(&self) -> Option<updates_workflow::WorkflowStage> {
        updates_workflow::current_stage(self.mode, &self.updates)
    }

    pub(crate) fn repos_workflow_stage(&self) -> Option<repos_workflow::WorkflowStage> {
        repos_workflow::current_stage(self.mode, &self.repos)
    }

    pub(crate) fn sync_output_from_logs(&mut self) {
        self.output_lines = self.logs.split('\n').map(|line| line.to_string()).collect();
        if self.output_scroll > self.output_lines.len() {
            self.output_scroll = self.output_lines.len().saturating_sub(1);
        }
    }

    pub(crate) fn set_logs(&mut self, log: String) {
        self.logs = log;
        self.sync_output_from_logs();
        self.output_scroll = 0;
    }

    pub(crate) fn push_logs(&mut self, chunk: &str) {
        if self.output_lines.is_empty() {
            self.output_lines.push(String::new());
        }
        let mut idx = self.output_lines.len().saturating_sub(1);
        for ch in chunk.chars() {
            match ch {
                '\r' => {
                    self.output_lines[idx].clear();
                }
                '\n' => {
                    let completed = self.output_lines[idx].clone();
                    self.update_phase_from_line(&completed);
                    self.output_lines.push(String::new());
                    idx = self.output_lines.len().saturating_sub(1);
                }
                _ => {
                    self.output_lines[idx].push(ch);
                }
            }
        }
        let current = self.output_lines[idx].clone();
        self.update_phase_from_line(&current);
        self.logs = self.output_lines.join("\n");
        if self.output_auto_scroll {
            self.output_scroll = self.output_lines.len().saturating_sub(1);
        }
    }

    pub(crate) fn clear_logs(&mut self) {
        self.logs.clear();
        self.output_lines.clear();
        self.output_scroll = 0;
        self.phase_label = None;
        self.phase_percent = None;
        self.derived_phase_percent = None;
        self.install_total_ops = None;
        self.remove_total_ops = None;
        self.unpack_done = 0;
        self.setup_done = 0;
        self.remove_done = 0;
        self.triggers_done = 0;
        self.shell.done_return_tab = None;
    }

    fn update_phase_from_line(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        let lc = line.to_lowercase();
        if lc.contains("newly installed") || lc.contains("upgraded") || lc.contains("to remove") {
            let mut total_install = 0u32;
            if let Some(n) = parse_count_before(&lc, "newly installed") {
                total_install += n;
            }
            if let Some(n) = parse_count_before(&lc, "upgraded") {
                total_install += n;
            }
            if total_install > 0 {
                self.install_total_ops = Some(total_install);
            }
            if let Some(n) = parse_count_before(&lc, "to remove") {
                self.remove_total_ops = Some(n);
            }
        }

        let label = if lc.contains("reading database") {
            Some("Reading database")
        } else if lc.contains("unpacking") {
            Some("Unpacking")
        } else if lc.contains("setting up") {
            Some("Setting up")
        } else if lc.contains("removing") {
            Some("Removing")
        } else if lc.contains("processing triggers") {
            Some("Processing triggers")
        } else {
            None
        };

        if let Some(l) = label {
            self.phase_label = Some(l.to_string());
        }

        if let Some(pct) = extract_percent(line) {
            self.phase_percent = Some(pct);
        }

        if lc.starts_with("unpacking ") {
            self.unpack_done = self.unpack_done.saturating_add(1);
            self.derived_phase_percent = compute_percent(self.unpack_done, self.install_total_ops);
        } else if lc.starts_with("setting up ") {
            self.setup_done = self.setup_done.saturating_add(1);
            self.derived_phase_percent = compute_percent(self.setup_done, self.install_total_ops);
        } else if lc.starts_with("removing ") {
            self.remove_done = self.remove_done.saturating_add(1);
            self.derived_phase_percent = compute_percent(self.remove_done, self.remove_total_ops);
        } else if lc.starts_with("processing triggers") {
            self.triggers_done = self.triggers_done.saturating_add(1);
            self.derived_phase_percent =
                compute_percent(self.triggers_done, self.install_total_ops);
        }
    }

    /// Create a new App.
    ///
    /// - If `file` is Some(path): file mode (.deb, .AppImage, .flatpak, .exe).
    /// - If `file` is None: apt-by-name mode.
    pub fn new(file: Option<PathBuf>) -> Self {
        match file {
            Some(path) => {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                let file_name_lower = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();

                if ext == "appimage" {
                    let file_name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("AppImage")
                        .to_string();

                    let status =
                        "AppImage ready. Press Enter or 'i' to install, 'q' to quit.".to_string();

                    return Self {
                        backend: Backend::AppImage,
                        file: Some(path),
                        installer: InstallerState {
                            safe_to_install: true,
                            ..InstallerState::default()
                        },
                        meta: DebMetadata {
                            package: file_name,
                            version: String::new(),
                            architecture: String::new(),
                            depends: String::new(),
                        },
                        logs: String::new(),
                        output_lines: Vec::new(),
                        output_scroll: 0,
                        output_auto_scroll: false,
                        output_view_height: 0,
                        output_max_scroll: 0,
                        status,
                        mode: UiMode::Info,
                        shell: ShellState::default(),
                        last_install_mode: UiMode::Info,
                        input_mode: InputMode::Nav,
                        pending_select_app_id: None,
                        post_install_success: false,
                        install_completed: false,
                        search_active: false,
                        search_query: String::new(),
                        search_results: Vec::new(),
                        search_selected: 0,
                        search_scroll: 0,
                        search_last_query: None,
                        install_task: None,
                        uninstall_task: None,
                        repo_task: None,
                        update_task: None,
                        events: AppEventQueue::new(),
                        repos: ReposState::default(),
                        updates: UpdatesState::default(),
                        settings: SettingsState::default(),
                        shortcuts: ShortcutsState::default(),
                        wayfire_settings: WayfireSettingsState::default(),
                        aisa: AisaState::default(),
                        usb: UsbState::default(),
                        install_packages_before: None,
                        install_spinner: Spinner::default(),
                        phase_label: None,
                        phase_percent: None,
                        derived_phase_percent: None,
                        install_total_ops: None,
                        remove_total_ops: None,
                        unpack_done: 0,
                        setup_done: 0,
                        remove_done: 0,
                        triggers_done: 0,
                        file_picker_dir: default_downloads_dir(),
                        file_picker_entries: Vec::new(),
                        file_picker_index: 0,
                        file_picker_scroll: 0,
                        file_picker_error: None,
                        file_picker_return_mode: UiMode::Info,
                        exit_return_mode: UiMode::Info,
                        sudo_buffer: String::new(),
                        sudo_error: None,
                        sudo_action: SudoAction::Install,
                        last_success: None,
                        install_in_progress: false,
                        uninstall_in_progress: false,
                        apps: AppsState::new(UiMode::Info),
                        uninstall_choice_index: 0,
                        uninstall_mode: UninstallMode::Remove,
                    };
                } else if file_name_lower.ends_with(".tar.gz")
                    || file_name_lower.ends_with(".tgz")
                    || file_name_lower.ends_with(".tar.xz")
                    || file_name_lower.ends_with(".tar.bz2")
                    || ext == "tar"
                {
                    let app_id = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("tarapp")
                        .to_string();

                    let status = "Tarball detected. Press Enter or 'i' to install into your home directory, 'q' to quit.".to_string();

                    return Self {
                        backend: Backend::Tarball,
                        file: Some(path),
                        installer: InstallerState {
                            safe_to_install: true,
                            ..InstallerState::default()
                        },
                        meta: DebMetadata {
                            package: app_id,
                            version: String::new(),
                            architecture: String::new(),
                            depends: String::new(),
                        },
                        logs: String::new(),
                        output_lines: Vec::new(),
                        output_scroll: 0,
                        output_auto_scroll: false,
                        output_view_height: 0,
                        output_max_scroll: 0,
                        status,
                        mode: UiMode::Info,
                        shell: ShellState::default(),
                        last_install_mode: UiMode::Info,
                        input_mode: InputMode::Nav,
                        pending_select_app_id: None,
                        post_install_success: false,
                        install_completed: false,
                        search_active: false,
                        search_query: String::new(),
                        search_results: Vec::new(),
                        search_selected: 0,
                        search_scroll: 0,
                        search_last_query: None,
                        install_task: None,
                        uninstall_task: None,
                        repo_task: None,
                        update_task: None,
                        events: AppEventQueue::new(),
                        repos: ReposState::default(),
                        updates: UpdatesState::default(),
                        settings: SettingsState::default(),
                        shortcuts: ShortcutsState::default(),
                        wayfire_settings: WayfireSettingsState::default(),
                        aisa: AisaState::default(),
                        usb: UsbState::default(),
                        install_packages_before: None,
                        install_spinner: Spinner::default(),
                        phase_label: None,
                        phase_percent: None,
                        derived_phase_percent: None,
                        install_total_ops: None,
                        remove_total_ops: None,
                        unpack_done: 0,
                        setup_done: 0,
                        remove_done: 0,
                        triggers_done: 0,
                        file_picker_dir: default_downloads_dir(),
                        file_picker_entries: Vec::new(),
                        file_picker_index: 0,
                        file_picker_scroll: 0,
                        file_picker_error: None,
                        file_picker_return_mode: UiMode::Info,
                        exit_return_mode: UiMode::Info,
                        sudo_buffer: String::new(),
                        sudo_error: None,
                        sudo_action: SudoAction::Install,
                        last_success: None,
                        install_in_progress: false,
                        uninstall_in_progress: false,
                        apps: AppsState::new(UiMode::Info),
                        uninstall_choice_index: 0,
                        uninstall_mode: UninstallMode::Remove,
                    };
                } else if ext == "flatpak" || ext == "flatpakref" {
                    let file_name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Flatpak")
                        .to_string();

                    let status = "Flatpak file ready. Press Enter or 'i' to install, 'q' to quit."
                        .to_string();

                    return Self {
                        backend: Backend::FlatpakFile,
                        file: Some(path),
                        installer: InstallerState {
                            safe_to_install: true,
                            ..InstallerState::default()
                        },
                        meta: DebMetadata {
                            package: file_name,
                            version: String::new(),
                            architecture: String::new(),
                            depends: String::new(),
                        },
                        logs: String::new(),
                        output_lines: Vec::new(),
                        output_scroll: 0,
                        output_auto_scroll: false,
                        output_view_height: 0,
                        output_max_scroll: 0,
                        status,
                        mode: UiMode::Info,
                        shell: ShellState::default(),
                        last_install_mode: UiMode::Info,
                        input_mode: InputMode::Nav,
                        pending_select_app_id: None,
                        post_install_success: false,
                        install_completed: false,
                        search_active: false,
                        search_query: String::new(),
                        search_results: Vec::new(),
                        search_selected: 0,
                        search_scroll: 0,
                        search_last_query: None,
                        install_task: None,
                        uninstall_task: None,
                        repo_task: None,
                        update_task: None,
                        events: AppEventQueue::new(),
                        repos: ReposState::default(),
                        updates: UpdatesState::default(),
                        settings: SettingsState::default(),
                        shortcuts: ShortcutsState::default(),
                        wayfire_settings: WayfireSettingsState::default(),
                        aisa: AisaState::default(),
                        usb: UsbState::default(),
                        install_packages_before: None,
                        install_spinner: Spinner::default(),
                        phase_label: None,
                        phase_percent: None,
                        derived_phase_percent: None,
                        install_total_ops: None,
                        remove_total_ops: None,
                        unpack_done: 0,
                        setup_done: 0,
                        remove_done: 0,
                        triggers_done: 0,
                        file_picker_dir: default_downloads_dir(),
                        file_picker_entries: Vec::new(),
                        file_picker_index: 0,
                        file_picker_scroll: 0,
                        file_picker_error: None,
                        file_picker_return_mode: UiMode::Info,
                        exit_return_mode: UiMode::Info,
                        sudo_buffer: String::new(),
                        sudo_error: None,
                        sudo_action: SudoAction::Install,
                        last_success: None,
                        install_in_progress: false,
                        uninstall_in_progress: false,
                        apps: AppsState::new(UiMode::Info),
                        uninstall_choice_index: 0,
                        uninstall_mode: UninstallMode::Remove,
                    };
                } else if ext == "exe" {
                    let file_name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("WindowsApp")
                        .to_string();

                    let mut logs = String::new();
                    if let Ok(info) = wine::collect_metadata(&path) {
                        use std::fmt::Write as _;
                        let _ = writeln!(logs, "Target: {}", info.exe_path.display());
                        let _ = writeln!(logs, "Size:   {} bytes", info.size_bytes);
                        if let Some(sig) = info.file_signature {
                            let _ = writeln!(logs, "File:   {sig}");
                        }
                        logs.push('\n');
                    }

                    logs.push_str("⚠ AIOS: Windows apps may not work correctly under Wine.\n");
                    logs.push_str(
                        "   Please check compatibility on https://appdb.winehq.org/ before installing.\n\n",
                    );

                    let status = "Windows EXE detected. Press Enter or 'i' to run installer via Wine, 'q' to quit.".to_string();

                    return Self {
                        backend: Backend::WineExe,
                        file: Some(path),
                        installer: InstallerState {
                            safe_to_install: true,
                            ..InstallerState::default()
                        },
                        meta: DebMetadata {
                            package: file_name,
                            version: String::new(),
                            architecture: String::new(),
                            depends: String::new(),
                        },
                        output_lines: logs.split('\n').map(|line| line.to_string()).collect(),
                        logs,
                        output_scroll: 0,
                        output_auto_scroll: false,
                        output_view_height: 0,
                        output_max_scroll: 0,
                        status,
                        mode: UiMode::Info,
                        shell: ShellState::default(),
                        last_install_mode: UiMode::Info,
                        input_mode: InputMode::Nav,
                        pending_select_app_id: None,
                        post_install_success: false,
                        install_completed: false,
                        search_active: false,
                        search_query: String::new(),
                        search_results: Vec::new(),
                        search_selected: 0,
                        search_scroll: 0,
                        search_last_query: None,
                        install_task: None,
                        uninstall_task: None,
                        repo_task: None,
                        update_task: None,
                        events: AppEventQueue::new(),
                        repos: ReposState::default(),
                        updates: UpdatesState::default(),
                        settings: SettingsState::default(),
                        shortcuts: ShortcutsState::default(),
                        wayfire_settings: WayfireSettingsState::default(),
                        aisa: AisaState::default(),
                        usb: UsbState::default(),
                        install_packages_before: None,
                        install_spinner: Spinner::default(),
                        phase_label: None,
                        phase_percent: None,
                        derived_phase_percent: None,
                        install_total_ops: None,
                        remove_total_ops: None,
                        unpack_done: 0,
                        setup_done: 0,
                        remove_done: 0,
                        triggers_done: 0,
                        file_picker_dir: default_downloads_dir(),
                        file_picker_entries: Vec::new(),
                        file_picker_index: 0,
                        file_picker_scroll: 0,
                        file_picker_error: None,
                        file_picker_return_mode: UiMode::Info,
                        exit_return_mode: UiMode::Info,
                        sudo_buffer: String::new(),
                        sudo_error: None,
                        sudo_action: SudoAction::Install,
                        last_success: None,
                        install_in_progress: false,
                        uninstall_in_progress: false,
                        apps: AppsState::new(UiMode::Info),
                        uninstall_choice_index: 0,
                        uninstall_mode: UninstallMode::Remove,
                    };
                } else {
                    let meta = read_deb_metadata(&path).unwrap_or_default();
                    let target = path.to_string_lossy().to_string();

                    let (safe, will_install, missing) =
                        simulate_install(&target).unwrap_or((false, vec![], vec![]));

                    let status = if safe {
                        "Ready. Press Enter or 'i' to install, 'q' to quit.".to_string()
                    } else {
                        "Cannot install safely: dependencies unresolved.".to_string()
                    };

                    return Self {
                        backend: Backend::Deb,
                        file: Some(path),
                        installer: InstallerState {
                            install_target: target,
                            will_install,
                            missing_deps: missing,
                            safe_to_install: safe,
                            ..InstallerState::default()
                        },
                        meta,
                        logs: String::new(),
                        output_lines: Vec::new(),
                        output_scroll: 0,
                        output_auto_scroll: false,
                        output_view_height: 0,
                        output_max_scroll: 0,
                        status,
                        mode: UiMode::Info,
                        shell: ShellState::default(),
                        last_install_mode: UiMode::Info,
                        input_mode: InputMode::Nav,
                        pending_select_app_id: None,
                        post_install_success: false,
                        install_completed: false,
                        search_active: false,
                        search_query: String::new(),
                        search_results: Vec::new(),
                        search_selected: 0,
                        search_scroll: 0,
                        search_last_query: None,
                        install_task: None,
                        uninstall_task: None,
                        repo_task: None,
                        update_task: None,
                        events: AppEventQueue::new(),
                        repos: ReposState::default(),
                        updates: UpdatesState::default(),
                        settings: SettingsState::default(),
                        shortcuts: ShortcutsState::default(),
                        wayfire_settings: WayfireSettingsState::default(),
                        aisa: AisaState::default(),
                        usb: UsbState::default(),
                        install_packages_before: None,
                        install_spinner: Spinner::default(),
                        phase_label: None,
                        phase_percent: None,
                        derived_phase_percent: None,
                        install_total_ops: None,
                        remove_total_ops: None,
                        unpack_done: 0,
                        setup_done: 0,
                        remove_done: 0,
                        triggers_done: 0,
                        file_picker_dir: default_downloads_dir(),
                        file_picker_entries: Vec::new(),
                        file_picker_index: 0,
                        file_picker_scroll: 0,
                        file_picker_error: None,
                        file_picker_return_mode: UiMode::Info,
                        exit_return_mode: UiMode::Info,
                        sudo_buffer: String::new(),
                        sudo_error: None,
                        sudo_action: SudoAction::Install,
                        last_success: None,
                        install_in_progress: false,
                        uninstall_in_progress: false,
                        apps: AppsState::new(UiMode::Info),
                        uninstall_choice_index: 0,
                        uninstall_mode: UninstallMode::Remove,
                    };
                }
            }
            None => Self {
                backend: Backend::AptName,
                file: None,
                installer: InstallerState::default(),
                meta: DebMetadata::default(),
                logs: String::new(),
                output_lines: Vec::new(),
                output_scroll: 0,
                output_auto_scroll: false,
                output_view_height: 0,
                output_max_scroll: 0,
                status: "Enter a package name and press Enter to simulate install, or 'q' to quit."
                    .to_string(),
                mode: UiMode::PackagePrompt,
                shell: ShellState::default(),
                last_install_mode: UiMode::PackagePrompt,
                input_mode: InputMode::Nav,
                pending_select_app_id: None,
                post_install_success: false,
                install_completed: false,
                search_active: false,
                search_query: String::new(),
                search_results: Vec::new(),
                search_selected: 0,
                search_scroll: 0,
                search_last_query: None,
                install_task: None,
                uninstall_task: None,
                repo_task: None,
                update_task: None,
                events: AppEventQueue::new(),
                repos: ReposState::default(),
                updates: UpdatesState::default(),
                settings: SettingsState::default(),
                shortcuts: ShortcutsState::default(),
                wayfire_settings: WayfireSettingsState::default(),
                aisa: AisaState::default(),
                usb: UsbState::default(),
                install_packages_before: None,
                install_spinner: Spinner::default(),
                phase_label: None,
                phase_percent: None,
                derived_phase_percent: None,
                install_total_ops: None,
                remove_total_ops: None,
                unpack_done: 0,
                setup_done: 0,
                remove_done: 0,
                triggers_done: 0,
                file_picker_dir: default_downloads_dir(),
                file_picker_entries: Vec::new(),
                file_picker_index: 0,
                file_picker_scroll: 0,
                file_picker_error: None,
                file_picker_return_mode: UiMode::PackagePrompt,
                exit_return_mode: UiMode::PackagePrompt,
                sudo_buffer: String::new(),
                sudo_error: None,
                sudo_action: SudoAction::Install,
                last_success: None,
                install_in_progress: false,
                uninstall_in_progress: false,
                apps: AppsState::new(UiMode::PackagePrompt),
                uninstall_choice_index: 0,
                uninstall_mode: UninstallMode::Remove,
            },
        }
    }

    pub fn app_event_sender(&self) -> Sender<AppEvent> {
        self.events.tx.clone()
    }

    pub fn drain_app_events(&mut self) {
        loop {
            let event = match self.events.rx.try_recv() {
                Ok(event) => event,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            };
            self.handle_app_event(event);
        }
    }

    fn handle_app_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::Hub(_) => {}
            AppEvent::Settings(settings_event) => {
                if matches!(
                    settings_event,
                    crate::hub::events::SettingsEvent::BluetoothChanged
                ) {
                    append_debug_log("[bluetooth-watch] routed BluetoothChanged");
                }
                if let Some(status) = self.settings.handle_event(settings_event) {
                    self.status = status;
                }
            }
        }
    }

    pub fn refresh_search_results(&mut self) {
        let query = self.search_query.trim();
        if query.len() < 3 {
            self.search_results.clear();
            self.search_selected = 0;
            self.search_scroll = 0;
            self.search_last_query = None;
            return;
        }
        if self.search_last_query.as_deref() == Some(query) {
            return;
        }
        self.search_last_query = Some(query.to_string());
        self.search_results = search_packages(query);
        self.search_selected = 0;
        self.search_scroll = 0;
    }

    fn compute_install_delta(&mut self) -> Vec<String> {
        let before = self.install_packages_before.take().unwrap_or_default();
        let after = snapshot_installed_packages();
        let mut delta: Vec<String> = after.difference(&before).cloned().collect();
        delta.sort();
        delta
    }

    /// Called in apt-by-name mode after user presses Enter in the package prompt.
    pub fn prepare_from_package_name(&mut self) {
        let pkg = self.installer.package_name_input.trim();
        if pkg.is_empty() {
            self.status = "Package name cannot be empty.".to_string();
            return;
        }

        self.backend = Backend::AptName;
        self.installer.install_target = pkg.to_string();
        self.installer.apt_package_name = Some(pkg.to_string());
        self.meta = DebMetadata::default();
        self.meta.package = pkg.to_string();

        let (safe, will_install, missing) =
            simulate_install(&self.installer.install_target).unwrap_or((false, vec![], vec![]));

        self.installer.safe_to_install = safe;
        self.installer.will_install = will_install;
        self.installer.missing_deps = missing;

        self.status = if safe {
            format!(
                "Simulation OK for '{}'. Press Enter or 'i' to install, 'q' to quit.",
                pkg
            )
        } else {
            format!("Cannot install '{}' safely: dependencies unresolved.", pkg)
        };

        self.mode = UiMode::Info;
        append_debug_log(&format!(
            "[installer-stage] {:?}",
            self.installer_workflow_stage()
        ));
    }

    pub fn begin_sudo_prompt(&mut self) {
        if !self.installer.safe_to_install {
            self.status = "Cannot install: dependencies unresolved.".to_string();
            return;
        }

        match self.backend {
            Backend::AppImage => {
                // AppImage does not require sudo; install directly.
                self.install_appimage();
            }
            Backend::FlatpakFile => {
                // Flatpak-from-file is installed as user; no sudo.
                self.install_flatpak();
            }
            Backend::Tarball => {
                // Tarball installs are per-user; no sudo.
                self.install_tarball();
            }
            Backend::WineExe => {
                // Wine EXE: run via Wine, no sudo.
                self.install_wine_exe();
            }
            Backend::Deb | Backend::AptName => {
                self.mode = UiMode::SudoPrompt;
                self.sudo_buffer.clear();
                self.sudo_error = None;
                self.sudo_action = SudoAction::Install;
                self.status = "AIOS needs your password to install this package.".to_string();
                append_debug_log(&format!(
                    "[installer-stage] {:?}",
                    self.installer_workflow_stage()
                ));
            }
        }
    }

    pub fn run_sudo_action(&mut self) {
        append_debug_log(&format!(
            "[sudo-submit] action={:?} mode={:?} update_in_progress={}",
            self.sudo_action, self.mode, self.updates.in_progress
        ));
        match self.sudo_action {
            SudoAction::Install => self.run_install_with_password(),
            SudoAction::Uninstall => self.run_uninstall_with_password(),
            SudoAction::RepoAdd => self.run_repo_add_with_password(),
            SudoAction::RepoRemove => self.run_repo_remove_with_password(),
            SudoAction::UpdateCheck => self.run_update_action(UpdateAction::Check),
            SudoAction::UpdateAll => self.run_update_action(UpdateAction::UpgradeAll),
            SudoAction::UpdateOne => {
                if let Some(action) = self.updates.action.clone() {
                    self.run_update_action(action);
                }
            }
        }
    }

    fn run_repo_add_with_password(&mut self) {
        if self.repos.in_progress {
            self.push_logs("[debug] repo_in_progress: ignoring re-entry\n");
            return;
        }
        let pwd = self.sudo_buffer.clone();
        if pwd.is_empty() {
            self.sudo_error = Some("Password cannot be empty".to_string());
            return;
        }
        let source = self.repos.input.trim().to_string();
        if !source.starts_with("ppa:") || !source.contains('/') {
            self.repos.error = Some("Expected format: ppa:owner/name".to_string());
            self.mode = UiMode::ReposAddPrompt;
            return;
        }

        self.repos.in_progress = true;
        self.repos.pending = Some(RepoAction::Add(source.clone()));
        self.mode = UiMode::Installing;
        self.status = "Adding repository… please wait.".to_string();
        self.clear_logs();
        self.install_spinner = Spinner::default();
        append_debug_log(&format!("[repos-stage] {:?}", self.repos_workflow_stage()));

        let (tx, rx) = mpsc::channel();
        let pwd_clone = pwd.clone();
        thread::spawn(move || {
            let add_label = format!("add-apt-repository -y {}", source);
            let _ = tx.send(CommandEvent::Line(format!("$ {add_label}\n")));
            let add_args = vec![
                "add-apt-repository".to_string(),
                "-y".to_string(),
                source.clone(),
            ];
            let mut ok = match run_sudo_command_stream(&add_args, &pwd_clone, &add_label, true, &tx)
            {
                Ok(code) => code == 0,
                Err(e) => {
                    let _ = tx.send(CommandEvent::Line(format!("Repo add failed: {e}\n")));
                    false
                }
            };

            if ok {
                let update_label = "apt-get update".to_string();
                let _ = tx.send(CommandEvent::Line(format!("$ {update_label}\n")));
                let update_args = vec!["apt-get".to_string(), "update".to_string()];
                ok = match run_sudo_command_stream(
                    &update_args,
                    &pwd_clone,
                    &update_label,
                    true,
                    &tx,
                ) {
                    Ok(code) => code == 0,
                    Err(e) => {
                        let _ = tx.send(CommandEvent::Line(format!("Repo update failed: {e}\n")));
                        false
                    }
                };
            }

            let _ = tx.send(CommandEvent::Done(if ok { 0 } else { 1 }));
        });
        self.repo_task = Some(rx);
        self.sudo_buffer.clear();
        self.sudo_error = None;
    }

    fn run_repo_remove_with_password(&mut self) {
        if self.repos.in_progress {
            self.push_logs("[debug] repo_in_progress: ignoring re-entry\n");
            return;
        }
        let pwd = self.sudo_buffer.clone();
        if pwd.is_empty() {
            self.sudo_error = Some("Password cannot be empty".to_string());
            return;
        }
        let Some(source) = self.repos.pending_remove.clone() else {
            self.sudo_error = Some("No PPA selected.".to_string());
            return;
        };

        self.repos.in_progress = true;
        self.repos.pending = Some(RepoAction::Remove(source.clone()));
        self.mode = UiMode::Installing;
        self.status = "Removing repository… please wait.".to_string();
        self.clear_logs();
        self.install_spinner = Spinner::default();
        append_debug_log(&format!("[repos-stage] {:?}", self.repos_workflow_stage()));

        let (tx, rx) = mpsc::channel();
        let pwd_clone = pwd.clone();
        thread::spawn(move || {
            let remove_label = format!("add-apt-repository -y -r {}", source);
            let _ = tx.send(CommandEvent::Line(format!("$ {remove_label}\n")));
            let remove_args = vec![
                "add-apt-repository".to_string(),
                "-y".to_string(),
                "-r".to_string(),
                source.clone(),
            ];
            let mut ok =
                match run_sudo_command_stream(&remove_args, &pwd_clone, &remove_label, true, &tx) {
                    Ok(code) => code == 0,
                    Err(e) => {
                        let _ = tx.send(CommandEvent::Line(format!("Repo remove failed: {e}\n")));
                        false
                    }
                };

            if ok {
                let update_label = "apt-get update".to_string();
                let _ = tx.send(CommandEvent::Line(format!("$ {update_label}\n")));
                let update_args = vec!["apt-get".to_string(), "update".to_string()];
                ok = match run_sudo_command_stream(
                    &update_args,
                    &pwd_clone,
                    &update_label,
                    true,
                    &tx,
                ) {
                    Ok(code) => code == 0,
                    Err(e) => {
                        let _ = tx.send(CommandEvent::Line(format!("Repo update failed: {e}\n")));
                        false
                    }
                };
            }

            let _ = tx.send(CommandEvent::Done(if ok { 0 } else { 1 }));
        });
        self.repo_task = Some(rx);
        self.sudo_buffer.clear();
        self.sudo_error = None;
    }

    fn run_update_action(&mut self, action: UpdateAction) {
        append_debug_log(&format!(
            "[update-run] entry action={:?} in_progress={} task_present={}",
            action,
            self.updates.in_progress,
            self.update_task.is_some()
        ));
        if self.updates.in_progress {
            self.push_logs("[debug] update_in_progress: ignoring re-entry\n");
            append_debug_log("[update-run] ignored: update_in_progress");
            return;
        }
        let pwd = self.sudo_buffer.clone();
        if pwd.is_empty() {
            self.sudo_error = Some("Password cannot be empty".to_string());
            append_debug_log("[update-run] abort: empty password");
            return;
        }

        let quiet_check = matches!(action, UpdateAction::Check) && self.updates.quiet;
        self.mode = if quiet_check {
            UiMode::Updates
        } else {
            UiMode::Updating
        };
        self.status = match action {
            UpdateAction::Check => "Checking for updates… please wait.".to_string(),
            UpdateAction::UpgradeAll => "Updating packages… please wait.".to_string(),
            UpdateAction::UpgradeOne(_) => "Updating package… please wait.".to_string(),
        };
        self.clear_logs();
        self.install_spinner = Spinner::default();
        self.output_auto_scroll = true;

        let (tx, rx) = mpsc::channel();
        self.update_task = Some(rx);
        self.updates.action = Some(action.clone());
        self.updates.in_progress = true;
        append_debug_log(&format!(
            "[updates-stage] {:?}",
            self.updates_workflow_stage()
        ));
        let pwd_clone = pwd.clone();
        let action_clone = action.clone();
        append_debug_log(&format!(
            "[update-run] spawning thread action={:?} quiet={}",
            action_clone, quiet_check
        ));
        thread::spawn(move || {
            append_debug_log(&format!("[update-thread] start action={:?}", action_clone));
            let run_cmd = |args: &[&str], label: &str| -> bool {
                append_debug_log(&format!(
                    "[update-thread-cmd] label=\"{}\" args={:?}",
                    label, args
                ));
                let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
                let res = run_sudo_command_stream(&args, &pwd_clone, label, true, &tx);
                append_debug_log(&format!(
                    "[update-thread-cmd] label=\"{}\" result={:?}",
                    label, res
                ));
                res.map(|code| code == 0).unwrap_or(false)
            };
            let ok = match action_clone {
                UpdateAction::Check => run_cmd(
                    &[
                        "env",
                        "DEBIAN_FRONTEND=noninteractive",
                        "NEEDRESTART_MODE=a",
                        "apt-get",
                        "-o",
                        "Dpkg::Use-Pty=0",
                        "update",
                    ],
                    "apt-get update",
                ),
                UpdateAction::UpgradeAll => {
                    let ok_update = run_cmd(
                        &[
                            "env",
                            "DEBIAN_FRONTEND=noninteractive",
                            "NEEDRESTART_MODE=a",
                            "apt-get",
                            "-o",
                            "Dpkg::Use-Pty=0",
                            "update",
                        ],
                        "apt-get update",
                    );
                    if !ok_update {
                        false
                    } else {
                        let _ = tx.send(CommandEvent::Line(
                            "\n--- Running upgrade ---\n".to_string(),
                        ));
                        run_cmd(
                            &[
                                "env",
                                "DEBIAN_FRONTEND=noninteractive",
                                "NEEDRESTART_MODE=a",
                                "apt-get",
                                "-o",
                                "Dpkg::Use-Pty=0",
                                "upgrade",
                                "-y",
                            ],
                            "apt-get upgrade",
                        )
                    }
                }
                UpdateAction::UpgradeOne(ref pkg) => {
                    let ok_update = run_cmd(
                        &[
                            "env",
                            "DEBIAN_FRONTEND=noninteractive",
                            "NEEDRESTART_MODE=a",
                            "apt-get",
                            "-o",
                            "Dpkg::Use-Pty=0",
                            "update",
                        ],
                        "apt-get update",
                    );
                    if !ok_update {
                        false
                    } else {
                        let _ = tx.send(CommandEvent::Line(format!("\n--- Updating {pkg} ---\n")));
                        run_cmd(
                            &[
                                "env",
                                "DEBIAN_FRONTEND=noninteractive",
                                "NEEDRESTART_MODE=a",
                                "apt-get",
                                "-o",
                                "Dpkg::Use-Pty=0",
                                "install",
                                "-y",
                                &pkg,
                            ],
                            "apt-get install",
                        )
                    }
                }
            };
            append_debug_log(&format!(
                "[update-thread] done action={:?} ok={}",
                action_clone, ok
            ));
            let _ = tx.send(CommandEvent::Done(if ok { 0 } else { 1 }));
        });
        self.sudo_buffer.clear();
        self.sudo_error = None;
        append_debug_log(&format!(
            "[update-run] receiver set action={:?} in_progress={}",
            self.updates.action, self.updates.in_progress
        ));
    }

    pub fn open_file_picker(&mut self) {
        self.file_picker_return_mode = self.mode;
        self.file_picker_dir = default_downloads_dir();
        self.refresh_file_picker();
        self.mode = UiMode::FilePicker;
        self.input_mode = InputMode::Nav;
    }

    pub fn refresh_file_picker(&mut self) {
        self.file_picker_entries.clear();
        self.file_picker_error = None;

        let dir = self.file_picker_dir.clone();
        if let Some(parent) = dir.parent() {
            self.file_picker_entries.push(FilePickerEntry {
                name: "..".to_string(),
                path: parent.to_path_buf(),
                is_dir: true,
            });
        }

        let read_dir = fs::read_dir(&dir);
        let Ok(read_dir) = read_dir else {
            self.file_picker_error = Some("Failed to read directory".to_string());
            return;
        };

        let mut dirs = Vec::new();
        let mut files = Vec::new();
        for entry in read_dir.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let is_dir = path.is_dir();
            let item = FilePickerEntry { name, path, is_dir };
            if is_dir {
                dirs.push(item);
            } else {
                files.push(item);
            }
        }
        dirs.sort_by_key(|e| e.name.to_lowercase());
        files.sort_by_key(|e| e.name.to_lowercase());
        self.file_picker_entries.extend(dirs);
        self.file_picker_entries.extend(files);
        self.file_picker_index = 0;
        self.file_picker_scroll = 0;
    }

    fn install_flatpak(&mut self) {
        self.mode = UiMode::Installing;
        self.status = "Installing Flatpak… please wait.".to_string();
        self.clear_logs();
        self.install_spinner = Spinner::default();

        let path = match &self.file {
            Some(p) => p.clone(),
            None => {
                self.push_logs("✘ Internal error: Flatpak install requested but no file set.\n");
                self.last_success = Some(false);
                self.status = "Installer internal error. Press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
                return;
            }
        };

        let display_name = if !self.meta.package.is_empty() {
            self.meta.package.clone()
        } else {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Flatpak")
                .to_string()
        };

        match flatpak::install_flatpak_file(&path) {
            Ok((true, mut log)) => {
                if !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str("\n✔ AIOS: Flatpak installation completed successfully.\n");
                self.set_logs(log);
                self.last_success = Some(true);
                self.status = format!(
                    "Flatpak '{}' installed successfully. Press Enter or 'q' to close.",
                    display_name
                );
                self.mode = UiMode::Done;
            }
            Ok((false, mut log)) => {
                if !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str("\n✘ AIOS: Flatpak installation finished with errors. See above.\n");
                self.set_logs(log);
                self.last_success = Some(false);
                self.status = "Flatpak install finished with errors. Press Enter or 'q' to close."
                    .to_string();
                self.mode = UiMode::Done;
            }
            Err(e) => {
                let mut log = format!("Flatpak installer crashed:\n{e}\n");
                log.push_str("\n✘ AIOS: Flatpak installer crashed. See error above.\n");
                self.set_logs(log);
                self.last_success = Some(false);
                self.status =
                    "Flatpak installer crashed – press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
            }
        }
    }

    fn install_appimage(&mut self) {
        self.mode = UiMode::Installing;
        self.status = "Installing AppImage… please wait.".to_string();
        self.clear_logs();
        self.install_spinner = Spinner::default();

        let path = match &self.file {
            Some(p) => p.clone(),
            None => {
                self.push_logs("✘ Internal error: AppImage install requested but no file set.\n");
                self.last_success = Some(false);
                self.status = "Installer internal error. Press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
                return;
            }
        };

        let display_name = if !self.meta.package.is_empty() {
            self.meta.package.clone()
        } else {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("AppImage")
                .to_string()
        };

        match appimage::install_appimage_file(&path, &display_name) {
            Ok((true, mut log)) => {
                if !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str("\n✔ AIOS: AppImage installation completed successfully.\n");
                self.set_logs(log);
                self.last_success = Some(true);
                self.status =
                    "AppImage installed successfully. Press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
            }
            Ok((false, mut log)) => {
                if !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str("\n✘ AIOS: AppImage installation finished with errors. See above.\n");
                self.set_logs(log);
                self.last_success = Some(false);
                self.status = "AppImage install finished with errors. Press Enter or 'q' to close."
                    .to_string();
                self.mode = UiMode::Done;
            }
            Err(e) => {
                let mut log = format!("AppImage installer crashed:\n{e}\n");
                log.push_str("\n✘ AIOS: AppImage installer crashed. See error above.\n");
                self.set_logs(log);
                self.last_success = Some(false);
                self.status =
                    "AppImage installer crashed – press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
            }
        }
    }

    fn install_wine_exe(&mut self) {
        self.mode = UiMode::Installing;
        self.status = "Running Windows installer via Wine… please wait.".to_string();
        self.clear_logs();
        self.install_spinner = Spinner::default();

        let path = match &self.file {
            Some(p) => p.clone(),
            None => {
                self.push_logs("✘ Internal error: Wine install requested but no file set.\n");
                self.last_success = Some(false);
                self.status = "Installer internal error. Press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
                return;
            }
        };

        let display_name = if !self.meta.package.is_empty() {
            self.meta.package.clone()
        } else {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("WindowsApp")
                .to_string()
        };

        let mut cfg = WineConfig::default();
        cfg.app_name = Some(display_name.clone());

        match wine::install_with_wine(&path, &cfg) {
            Ok(res) => {
                let mut log = String::new();
                if let Some(ver) = res.wine_version {
                    log.push_str(&format!("Wine version: {ver}\n"));
                }
                log.push_str(&format!("WINEPREFIX:  {}\n\n", res.prefix_used.display()));
                log.push_str(&res.output);

                if let Some(lp) = res.log_path {
                    log.push_str(&format!("\nLog saved to: {}\n", lp.display()));
                }
                if let Some(code) = res.exit_code {
                    log.push_str(&format!("\nWine process exit code: {code}\n"));
                } else {
                    log.push_str("\nWine process exit code: unavailable\n");
                }

                match res.status {
                    WineInstallStatus::Succeeded => {
                        log.push_str("\n✔ AIOS: Wine installer completed successfully.\n");
                        self.status = format!(
                            "Windows app '{}' installed (via Wine). Press Enter or 'q' to close.",
                            display_name
                        );
                        self.last_success = Some(true);
                    }
                    WineInstallStatus::Failed => {
                        log.push_str(
                            "\n✘ AIOS: Wine installation finished with errors. See above.\n",
                        );
                        self.status =
                            "Wine install finished with errors. Press Enter or 'q' to close."
                                .to_string();
                        self.last_success = Some(false);
                    }
                    WineInstallStatus::Aborted => {
                        log.push_str("\nℹ AIOS: Wine installer aborted.\n");
                        self.status =
                            "Wine installer was aborted. Press Enter or 'q' to close.".to_string();
                        self.last_success = Some(false);
                    }
                }

                self.set_logs(log);
                self.mode = UiMode::Done;
            }
            Err(e) => {
                let mut log = format!("Wine installer crashed:\n{e}\n");
                log.push_str("\n✘ AIOS: Wine installer crashed. See error above.\n");
                self.set_logs(log);
                self.last_success = Some(false);
                self.status = "Wine installer crashed – press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
            }
        }
    }

    pub fn run_install_with_password(&mut self) {
        if self.install_in_progress {
            self.push_logs("[debug] install_in_progress: ignoring re-entry\n");
            return;
        }

        self.install_in_progress = true;

        if self.mode == UiMode::Installing {
            self.sudo_error = Some("Install already in progress.".to_string());
            self.install_in_progress = false;
            return;
        }

        let pwd = self.sudo_buffer.clone();
        if pwd.is_empty() {
            self.sudo_error = Some("Password cannot be empty".to_string());
            self.install_in_progress = false;
            return;
        }

        if self.installer.install_target.is_empty() {
            self.sudo_error = Some("No install target set.".to_string());
            self.install_in_progress = false;
            return;
        }

        self.mode = UiMode::Installing;
        self.status = "Installing package… please wait.".to_string();
        self.clear_logs();
        self.install_spinner = Spinner::default();
        self.output_auto_scroll = true;
        self.install_packages_before = Some(snapshot_installed_packages());
        append_debug_log(&format!(
            "[installer-stage] {:?}",
            self.installer_workflow_stage()
        ));

        match crate::install::spawn_install_with_password(&self.installer.install_target, &pwd) {
            Ok(rx) => {
                self.install_task = Some(rx);
                // clear password after use
                self.sudo_buffer.clear();
                self.sudo_error = None;
            }
            Err(e) => {
                let mut log = format!("Installer crashed:\n{e}\n");
                log.push_str("\n✘ AIOS: Installer crashed. See error above.\n");
                self.set_logs(log);
                self.last_success = Some(false);
                self.post_install_success = false;
                self.install_packages_before = None;
                self.status = "Installer crashed – press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
                self.output_auto_scroll = false;
                self.install_in_progress = false;
            }
        }
    }

    pub fn run_uninstall_with_password(&mut self) {
        if self.uninstall_in_progress {
            self.push_logs("[debug] uninstall_in_progress: ignoring re-entry\n");
            return;
        }

        self.uninstall_in_progress = true;

        let pwd = self.sudo_buffer.clone();
        if pwd.is_empty() {
            self.sudo_error = Some("Password cannot be empty".to_string());
            self.uninstall_in_progress = false;
            return;
        }

        let app_item = match self.apps.pending_uninstall.clone() {
            Some(app) => app,
            None => {
                self.sudo_error = Some("No app selected for uninstall.".to_string());
                self.uninstall_in_progress = false;
                return;
            }
        };

        if !matches!(
            app_item.meta,
            BackendMeta::Apt { .. } | BackendMeta::Deb { .. }
        ) {
            self.status = "Uninstall only supported for apt/.deb apps.".to_string();
            self.uninstall_in_progress = false;
            return;
        }

        let plan = app_item.uninstall_plan_with_mode(self.uninstall_mode);

        self.mode = UiMode::Installing;
        self.status = "Uninstalling package… please wait.".to_string();
        self.clear_logs();
        self.install_spinner = Spinner::default();
        self.output_auto_scroll = true;

        let (tx, rx) = mpsc::channel();
        let plan = plan.clone();
        let app_item_clone = app_item.clone();
        let pwd_clone = pwd.clone();
        thread::spawn(move || {
            let ok = crate::install::run_uninstall_plan_stream(&plan, &pwd_clone, &tx);
            if ok {
                let _ = tx.send(CommandEvent::Line(
                    "\n✔ AIOS: Uninstall completed successfully.\n".to_string(),
                ));
                let _ = tx.send(CommandEvent::Line(
                    "\n--- Dependency Cleanup ---\n".to_string(),
                ));
                cleanup_introducted_packages_stream(&app_item_clone, &pwd_clone, &tx);
            } else {
                let _ = tx.send(CommandEvent::Line(
                    "\n✘ AIOS: Uninstall finished with errors. See above.\n".to_string(),
                ));
            }
            let _ = tx.send(CommandEvent::Done(if ok { 0 } else { 1 }));
        });
        self.uninstall_task = Some(rx);
        self.sudo_buffer.clear();
        self.sudo_error = None;
    }

    pub fn resolve_launcher_prompt(&mut self, create_launcher: bool) {
        let pending = match self.installer.pending_install.take() {
            Some(p) => p,
            None => return,
        };

        let mut log = pending.log;
        let mut launcher_path: Option<PathBuf> = None;

        if create_launcher {
            log.push_str("[debug] desktop/launcher handling started\n");
            match desktop::create_terminal_launcher(&pending.pkg_name, &pending.display) {
                Ok(path) => {
                    log.push_str(&format!(
                        "✔ AIOS: Created TUI launcher at: {}\n",
                        path.display()
                    ));
                    launcher_path = Some(path);
                    self.status = format!(
                        "Installed successfully. Launcher created for '{}'. Press Enter or 'q' to close.",
                        pending.display
                    );
                }
                Err(e) => {
                    log.push_str(&format!(
                        "✘ AIOS: Failed to create launcher for {}: {e}\n",
                        pending.pkg_name
                    ));
                    self.status = format!(
                        "Installed successfully, but could not create launcher for '{}'. You can still run it from the terminal.",
                        pending.display
                    );
                }
            }
            log.push_str("[debug] desktop/launcher handling finished\n");
        } else {
            self.status = format!(
                "Installed successfully. No launcher created for '{}'. Press Enter or 'q' to close.",
                pending.display
            );
        }

        let introduced_packages = self.compute_install_delta();
        self.persist_install_record(
            &pending.pkg_name,
            launcher_path,
            introduced_packages,
            &mut log,
        );
        self.record_ppa_provenance_from_install(&pending.pkg_name, &mut log);
        log.push_str("\n✔ AIOS: Installation completed successfully.\n");
        if matches!(self.backend, Backend::Deb) {
            log.push_str(&format!(
                "[debug] deb success (launcher prompt): mode=Done last_success=true post_install_success=true file_mode={}\n",
                self.file.is_some()
            ));
            append_debug_log(&format!(
                "[launcher-success] mode=Done last_success=true post_install_success=true backend=Deb file_mode={}",
                self.file.is_some()
            ));
        }
        self.set_logs(log);
        self.last_success = Some(true);
        self.post_install_success = true;
        self.install_completed = true;
        self.mode = UiMode::Done;
        self.output_auto_scroll = false;
    }

    pub fn poll_install_events(&mut self) {
        let Some(rx) = self.install_task.take() else {
            return;
        };
        let (rx, finished) = self.poll_task_receiver(rx, |app, success| {
            app.finish_install(success);
        });
        if !finished {
            self.install_task = Some(rx);
        }
    }

    pub fn poll_uninstall_events(&mut self) {
        let Some(rx) = self.uninstall_task.take() else {
            return;
        };
        let (rx, finished) = self.poll_task_receiver(rx, |app, success| {
            app.finish_uninstall(success);
        });
        if !finished {
            self.uninstall_task = Some(rx);
        }
    }

    pub fn poll_repo_events(&mut self) {
        let Some(rx) = self.repo_task.take() else {
            return;
        };
        let (rx, finished) = self.poll_task_receiver(rx, |app, success| {
            app.finish_repo_action(success);
        });
        if !finished {
            self.repo_task = Some(rx);
        }
    }

    pub fn poll_update_events(&mut self) {
        if self.updates.in_progress && self.update_task.is_none() {
            self.updates.in_progress = false;
            self.updates.action = None;
            self.updates.last_error = Some("Update refresh failed (no task)".to_string());
            self.updates.quiet = false;
            self.updates.quiet_log.clear();
            append_debug_log("[update-poll] in_progress but no task -> error");
            return;
        }
        let Some(rx) = self.update_task.take() else {
            return;
        };
        append_debug_log(&format!(
            "[update-poll] begin in_progress={} task_present=true",
            self.updates.in_progress
        ));
        let mut finished = false;
        loop {
            match rx.try_recv() {
                Ok(CommandEvent::Line(line)) => {
                    append_debug_log("[update-poll] line");
                    let quiet = self.updates.quiet
                        && matches!(self.updates.action, Some(UpdateAction::Check));
                    if quiet {
                        self.updates.quiet_log.push_str(&line);
                    } else {
                        self.push_logs(&line);
                    }
                }
                Ok(CommandEvent::Done(code)) => {
                    append_debug_log(&format!("[update-poll] done code={}", code));
                    self.finish_update_action(code == 0);
                    finished = true;
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    append_debug_log("[update-poll] disconnected");
                    self.finish_update_action(false);
                    finished = true;
                    break;
                }
            }
        }
        if !finished {
            self.update_task = Some(rx);
        }
    }

    fn poll_task_receiver<F>(
        &mut self,
        rx: Receiver<CommandEvent>,
        mut finish: F,
    ) -> (Receiver<CommandEvent>, bool)
    where
        F: FnMut(&mut Self, bool),
    {
        let mut finished = false;
        loop {
            match rx.try_recv() {
                Ok(CommandEvent::Line(line)) => {
                    self.push_logs(&line);
                }
                Ok(CommandEvent::Done(code)) => {
                    finish(self, code == 0);
                    finished = true;
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    finish(self, false);
                    finished = true;
                    break;
                }
            }
        }
        (rx, finished)
    }

    fn finish_repo_action(&mut self, success: bool) {
        let pending = self.repos.pending.take();
        append_debug_log(&format!(
            "[repo-finish] success={} action={:?}",
            success, pending
        ));
        if success {
            if let Some(action) = pending {
                let mut db = PpaDb::load();
                match action {
                    RepoAction::Add(source) => db.upsert_source(&source),
                    RepoAction::Remove(source) => db.remove(&source),
                }
                if let Err(e) = db.save() {
                    self.push_logs(&format!("[debug] ppa db save failed: {e}\n"));
                }
            }
            self.last_success = Some(true);
            self.status = "Repository updated. Press Enter to continue.".to_string();
        } else {
            self.last_success = Some(false);
            self.status = "Repository update failed. Press Enter to continue.".to_string();
        }
        self.shell.done_return_tab = Some(TopTab::Ppas);
        self.mode = UiMode::Done;
        self.repos.in_progress = false;
        self.repos.pending_remove = None;
        self.repos.pending_remove_impact = None;
        self.repos.list_cache_valid = false;
        self.repos.input.clear();
        self.repos.error = None;
        append_debug_log(&format!("[repos-stage] {:?}", self.repos_workflow_stage()));
    }

    fn finish_update_action(&mut self, success: bool) {
        append_debug_log(&format!(
            "[update-finish] success={} action={:?} quiet={}",
            success, self.updates.action, self.updates.quiet
        ));
        let action = self.updates.action.clone();
        if success {
            let packages = query_upgradable_packages();
            self.updates.packages = packages;
            self.updates.available = !self.updates.packages.is_empty();
            self.updates.checked = true;
            self.updates.last_error = None;
            if matches!(action, Some(UpdateAction::Check)) {
                self.last_success = None;
                self.status = "Update check completed.".to_string();
                self.shell.current_tab = TopTab::Updates;
                self.mode = UiMode::Updates;
            } else {
                self.last_success = Some(true);
                self.status = "Update action completed. Press Enter to continue.".to_string();
                self.shell.done_return_tab = Some(TopTab::Updates);
                self.mode = UiMode::Done;
            }
        } else {
            self.last_success = Some(false);
            self.status = "Update action failed. Press Enter to continue.".to_string();
            self.shell.done_return_tab = Some(TopTab::Updates);
            self.mode = UiMode::Done;
            if self.updates.quiet_log.is_empty() {
                self.updates.last_error = Some("Update check failed.".to_string());
            } else {
                self.updates.last_error = Some("Update check failed. See output.".to_string());
                self.set_logs(self.updates.quiet_log.clone());
            }
        }
        append_debug_log(&format!(
            "[update-finish] mode={:?} status=\"{}\"",
            self.mode, self.status
        ));
        self.updates.in_progress = false;
        self.updates.action = None;
        self.output_auto_scroll = false;
        self.updates.quiet = false;
        self.updates.quiet_log.clear();
        append_debug_log(&format!(
            "[updates-stage] {:?}",
            self.updates_workflow_stage()
        ));
    }

    fn finish_uninstall(&mut self, success: bool) {
        let app_item = match self.apps.pending_uninstall.clone() {
            Some(app) => app,
            None => {
                self.last_success = Some(false);
                self.status = "Uninstall failed. Press Enter or 'q' to continue.".to_string();
                self.mode = UiMode::Done;
                self.post_install_success = false;
                self.uninstall_in_progress = false;
                return;
            }
        };

        if success {
            self.last_success = Some(true);
            self.status = "Uninstall successful. Press Enter or 'q' to continue.".to_string();

            let mut db = InstalledDb::load();
            db.remove(&app_item.app_id);
            if let Err(e) = db.save() {
                self.push_logs(&format!("[debug] db save failed: {e}\n"));
            }

            self.repos.pending_review = None;
            if let Some(source_value) = PpaDb::load()
                .provenance
                .iter()
                .find(|p| p.package_name == app_item.app_id)
                .map(|p| p.source_value.clone())
            {
                let ppa_db = PpaDb::load();
                let remaining = ppa_db
                    .provenance
                    .iter()
                    .filter(|p| p.source_value == source_value)
                    .filter(|p| db.apps.iter().any(|a| a.app_id == p.package_name))
                    .count();
                if remaining == 0 {
                    self.repos.pending_review = Some(source_value);
                }
            }

            self.apps.system_cache_valid = false;
            self.apps.managed_cache_valid = false;
            self.mode = UiMode::Done;
            self.post_install_success = true;
        } else {
            self.last_success = Some(false);
            self.status = "Uninstall failed. Press Enter or 'q' to continue.".to_string();
            self.mode = UiMode::Done;
            self.post_install_success = false;
        }

        self.output_auto_scroll = false;
        self.uninstall_in_progress = false;
        self.apps.pending_uninstall = None;
    }

    fn finish_install(&mut self, success: bool) {
        if !success {
            self.push_logs("\n✘ AIOS: Installation finished with errors. See above.\n");
            self.last_success = Some(false);
            self.post_install_success = false;
            self.install_packages_before = None;
            self.status = "Install finished with errors. Press Enter or 'q' to close.".to_string();
            self.mode = UiMode::Done;
            self.output_auto_scroll = false;
            self.install_in_progress = false;
            return;
        }

        let mut log = self.logs.clone();
        if !log.ends_with('\n') {
            log.push('\n');
        }
        log.push_str("[debug] spawn_install_with_password returned success\n");

        let launcher_decision = self.prepare_install_launcher_decision(log);
        if let Some(pending_install) = launcher_decision.pending_install {
            self.installer.pending_install = Some(pending_install);
            self.clear_logs();
            self.status = "Create a terminal launcher for this app? (y = yes, n = no)".to_string();
            self.last_success = Some(true);
            self.mode = UiMode::LauncherPrompt;
            self.install_in_progress = false;
            self.sudo_buffer.clear();
            self.sudo_error = None;
            return;
        }

        self.status = launcher_decision.status;
        self.finalize_install_success(
            launcher_decision.pkg_name,
            launcher_decision.launcher_path,
            launcher_decision.log,
        );
    }

    pub fn toggle_launcher_for_app(&mut self, app_item: &InstalledApp) {
        let Some(path_str) = app_item.launcher_path.as_deref() else {
            self.status = "AIOS: No launcher to toggle".to_string();
            self.push_logs("AIOS: No launcher to toggle\n");
            return;
        };

        let mut path = PathBuf::from(path_str);
        if !is_aios_launcher_path(&path) {
            self.status =
                "AIOS: Launcher toggle not available for package-provided launchers".to_string();
            self.push_logs("AIOS: Launcher toggle not available for package-provided launchers\n");
            return;
        }

        if path_str.ends_with(".desktop.disabled") {
            match migrate_legacy_launcher(&path) {
                Ok(new_path) => {
                    path = new_path.clone();
                    let mut db = InstalledDb::load();
                    if let Some(idx) = db.apps.iter().position(|a| a.app_id == app_item.app_id) {
                        db.apps[idx].launcher_path = Some(new_path.to_string_lossy().to_string());
                        if let Err(e) = db.save() {
                            self.push_logs(&format!("AIOS: Failed to update DB: {e}\n"));
                        }
                    }
                }
                Err(e) => {
                    self.status = format!("AIOS: Failed to migrate legacy launcher: {e}");
                    self.push_logs(&format!("AIOS: Failed to migrate legacy launcher: {e}\n"));
                    return;
                }
            }
        }

        if !path.exists() {
            self.status = "AIOS: Launcher file not found".to_string();
            self.push_logs("AIOS: Launcher file not found\n");
            return;
        }

        let currently_disabled = match desktop_entry_nodisplay(&path) {
            Ok(Some(true)) => true,
            Ok(Some(false)) | Ok(None) => false,
            Err(e) => {
                self.status = format!("AIOS: Launcher file malformed: {e}");
                self.push_logs(&format!("AIOS: Launcher file malformed: {e}\n"));
                return;
            }
        };

        let new_disabled = !currently_disabled;
        if let Err(e) = set_desktop_entry_nodisplay(&path, new_disabled) {
            self.status = format!("AIOS: Failed to toggle launcher: {e}");
            self.push_logs(&format!("AIOS: Failed to toggle launcher: {e}\n"));
            return;
        }

        let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
        let _ = Command::new("update-desktop-database")
            .arg(PathBuf::from(home).join(".local/share/applications"))
            .status();

        let message = if new_disabled {
            "AIOS: Launcher disabled"
        } else {
            "AIOS: Launcher enabled"
        };
        self.status = message.to_string();
        self.push_logs(&format!("{message}\n"));
    }

    fn persist_install_record(
        &mut self,
        pkg_name: &str,
        launcher_path: Option<PathBuf>,
        introduced_packages: Vec<String>,
        log: &mut String,
    ) {
        if matches!(self.backend, Backend::AptName | Backend::Deb) {
            log.push_str("[debug] db load\n");
            let mut db = InstalledDb::load();
            let source = match self.backend {
                Backend::AptName => InstallSource::AptName,
                Backend::Deb => InstallSource::DebFile,
                _ => InstallSource::AptName,
            };

            let fallback_app_id = self
                .file
                .as_ref()
                .and_then(|path| path.file_stem().and_then(|s| s.to_str()))
                .unwrap_or("unknown")
                .to_string();

            let app_id = if pkg_name.is_empty() {
                fallback_app_id.clone()
            } else {
                pkg_name.to_string()
            };

            let display_name = if !self.meta.package.is_empty() {
                self.meta.package.clone()
            } else {
                app_id.clone()
            };

            let meta = match source {
                InstallSource::AptName => BackendMeta::Apt {
                    package_name: app_id.clone(),
                },
                InstallSource::DebFile => BackendMeta::Deb {
                    package_name: app_id.clone(),
                },
                _ => BackendMeta::Apt {
                    package_name: app_id.clone(),
                },
            };

            let version_pkg = if !self.meta.package.is_empty() {
                self.meta.package.clone()
            } else {
                app_id.clone()
            };
            let installed_version = query_installed_version(&version_pkg).or_else(|| {
                if self.meta.version.is_empty() {
                    None
                } else {
                    Some(self.meta.version.clone())
                }
            });
            let update_strategy = match source {
                InstallSource::AptName => UpdateStrategy::AptManaged,
                InstallSource::DebFile => UpdateStrategy::ManualDeb,
                _ => UpdateStrategy::Unknown,
            };

            let app_id_for_select = app_id.clone();
            let installed = InstalledApp {
                app_id,
                display_name,
                source,
                profile: InstallProfile::for_source(source),
                installed_version,
                update_strategy,
                trust: RecordTrust::Verified,
                introduced_packages,
                launcher_path: launcher_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string()),
                icon_path: None,
                meta,
            };

            log.push_str("[debug] db upsert\n");
            db.upsert(installed);
            if let Err(e) = db.save() {
                log.push_str(&format!("[debug] db save failed: {e}\n"));
            } else {
                log.push_str("[debug] db save success\n");
            }
            self.pending_select_app_id = Some(app_id_for_select);
            self.apps.managed_cache_valid = false;
        }
    }

    fn finalize_install_success(
        &mut self,
        pkg_name: String,
        launcher_path: Option<PathBuf>,
        mut log: String,
    ) {
        let introduced_packages = self.compute_install_delta();
        self.persist_install_record(&pkg_name, launcher_path, introduced_packages, &mut log);
        self.record_ppa_provenance_from_install(&pkg_name, &mut log);

        log.push_str(&format!("[debug] ui status pre-final: '{}'\n", self.status));
        log.push_str("\n✔ AIOS: Installation completed successfully.\n");
        log.push_str("[debug] ui success state assignment\n");
        if matches!(self.backend, Backend::Deb) {
            log.push_str(&format!(
                "[debug] deb success: mode=Done last_success=true post_install_success=true file_mode={}\n",
                self.file.is_some()
            ));
            append_debug_log(&format!(
                "[deb-success] mode=Done last_success=true post_install_success=true backend=Deb file_mode={}",
                self.file.is_some()
            ));
        }
        self.set_logs(log);
        self.last_success = Some(true);
        self.post_install_success = true;
        self.install_completed = true;
        self.mode = UiMode::Done;
        self.output_auto_scroll = false;
        self.install_in_progress = false;
    }

    fn prepare_install_launcher_decision(&mut self, mut log: String) -> InstallLauncherDecision {
        let pkg_name = if let Some(pkg) = &self.installer.apt_package_name {
            pkg.clone()
        } else if !self.meta.package.is_empty() {
            self.meta.package.clone()
        } else {
            String::new()
        };
        log.push_str(&format!("[debug] package name resolved: '{}'\n", pkg_name));

        let mut candidate_packages: Vec<String> = Vec::new();
        if !pkg_name.is_empty() {
            candidate_packages.push(pkg_name.clone());
        }
        for pkg in &self.installer.will_install {
            if !candidate_packages.contains(pkg) {
                candidate_packages.push(pkg.clone());
            }
        }
        let detected_launcher_path = desktop::first_desktop_entry_for_packages(&candidate_packages);
        let package_ships_desktop_entry = candidate_packages
            .iter()
            .any(|pkg| matches!(desktop::package_has_desktop_entry(pkg), Ok(true)));

        if let Some(path) = &detected_launcher_path {
            log.push_str(&format!(
                "[debug] package desktop entry detected: {}\n",
                path.display()
            ));
        } else {
            log.push_str("[debug] package desktop entry not detected\n");
        }
        if package_ships_desktop_entry && detected_launcher_path.is_none() {
            log.push_str(
                "[debug] package ships a .desktop entry, but no primary launcher path was resolved\n",
            );
        }

        if !pkg_name.is_empty() && !package_ships_desktop_entry {
            let display = if !self.meta.package.is_empty() {
                self.meta.package.clone()
            } else {
                pkg_name.clone()
            };
            let assume_cli = is_command_in_path(&pkg_name);
            if assume_cli {
                log.push_str("[debug] cli detection: binary found in PATH\n");
            } else {
                log.push_str("[debug] cli detection: binary not found in PATH\n");
            }
            return InstallLauncherDecision {
                pkg_name: pkg_name.clone(),
                launcher_path: None,
                status: String::new(),
                log,
                pending_install: Some(PendingInstall {
                    log: String::new(),
                    pkg_name,
                    display,
                }),
            };
        }

        let mut launcher_path = None;
        let status = if !pkg_name.is_empty() {
            let display = if !self.meta.package.is_empty() {
                self.meta.package.clone()
            } else {
                pkg_name.clone()
            };

            if let Some(path) = detected_launcher_path {
                log.push_str(&format!(
                    "ℹ AIOS: Package '{}' already provides a .desktop entry; not creating another.\n",
                    pkg_name
                ));
                log.push_str(&format!(
                    "[debug] package launcher path discovered: {}\n",
                    path.display()
                ));
                launcher_path = Some(path);
                format!(
                    "Installed successfully. '{}' already had a launcher. Press Enter or 'q' to close.",
                    display
                )
            } else {
                self.status.clone()
            }
        } else {
            "Installed successfully, but AIOS could not determine the package name for launcher."
                .to_string()
        };

        InstallLauncherDecision {
            pkg_name,
            launcher_path,
            status,
            log,
            pending_install: None,
        }
    }

    fn record_ppa_provenance_from_install(&mut self, pkg_name: &str, log: &mut String) {
        if !matches!(self.backend, Backend::AptName) {
            return;
        }
        if pkg_name.is_empty() {
            return;
        }
        let Some((installed_version, source_value)) = apt_policy_installed_ppa(pkg_name) else {
            log.push_str("[debug] ppa provenance: no matching PPA origin found\n");
            return;
        };

        let mut db = PpaDb::load();
        if !db.ppas.iter().any(|p| p.source_value == source_value) {
            log.push_str("[debug] ppa provenance: origin not AIOS-managed\n");
            return;
        }

        db.record_provenance(pkg_name, &installed_version, &source_value);
        if let Err(e) = db.save() {
            log.push_str(&format!("[debug] ppa db save failed: {e}\n"));
        } else {
            log.push_str(&format!(
                "[debug] ppa provenance recorded: {pkg_name} -> {source_value}\n"
            ));
        }
    }

    fn install_tarball(&mut self) {
        self.mode = UiMode::Installing;
        self.status = "Installing tarball… please wait.".to_string();
        self.clear_logs();
        self.install_spinner = Spinner::default();

        let path = match &self.file {
            Some(p) => p.clone(),
            None => {
                self.push_logs("✘ Internal error: Tarball install requested but no file set.\n");
                self.last_success = Some(false);
                self.status = "Installer internal error. Press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
                return;
            }
        };

        let app_id = if !self.meta.package.is_empty() {
            self.meta.package.clone()
        } else {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("tarapp")
                .to_string()
        };

        match tarball::install_tarball(&path, &app_id) {
            Ok((true, mut log)) => {
                if !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str("\n✔ AIOS: Tarball installation completed successfully.\n");
                self.set_logs(log);
                self.last_success = Some(true);
                self.status = format!(
                    "Installed tarball app '{}'. Press Enter or 'q' to close.",
                    app_id
                );
                self.mode = UiMode::Done;
            }
            Ok((false, mut log)) => {
                if !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str("\n✘ AIOS: Tarball installation finished with errors. See above.\n");
                self.set_logs(log);
                self.last_success = Some(false);
                self.status = "Tarball install finished with errors. Press Enter or 'q' to close."
                    .to_string();
                self.mode = UiMode::Done;
            }
            Err(e) => {
                let mut log = format!("Tarball installer crashed:\n{e}\n");
                log.push_str("\n✘ AIOS: Tarball installer crashed. See error above.\n");
                self.set_logs(log);
                self.last_success = Some(false);
                self.status =
                    "Tarball installer crashed – press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
            }
        }
    }
}

struct InstallLauncherDecision {
    pkg_name: String,
    launcher_path: Option<PathBuf>,
    status: String,
    log: String,
    pending_install: Option<PendingInstall>,
}

fn query_installed_version(pkg_name: &str) -> Option<String> {
    let output = Command::new("dpkg-query")
        .args(["-W", "-f=${Version}", pkg_name])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if version.is_empty() {
        None
    } else {
        Some(version)
    }
}

fn query_upgradable_packages() -> Vec<String> {
    let output = Command::new("apt").args(["list", "--upgradable"]).output();
    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut packages = Vec::new();
    for line in stdout.lines() {
        if line.starts_with("Listing...") {
            continue;
        }
        let name = line.split('/').next().unwrap_or("").trim();
        if !name.is_empty() {
            packages.push(name.to_string());
        }
    }
    packages.sort();
    packages.dedup();
    packages
}

fn extract_ppa_source_from_url(url: &str) -> Option<String> {
    let path = if let Some(pos) = url.find("ppa.launchpadcontent.net/") {
        &url[pos + "ppa.launchpadcontent.net/".len()..]
    } else if let Some(pos) = url.find("ppa.launchpad.net/") {
        &url[pos + "ppa.launchpad.net/".len()..]
    } else {
        return None;
    };
    let mut parts = path.split('/').filter(|p| !p.is_empty());
    let owner = parts.next()?;
    let name = parts.next()?;
    Some(format!("ppa:{owner}/{name}"))
}

fn apt_policy_installed_ppa(pkg_name: &str) -> Option<(String, String)> {
    let output = Command::new("apt-cache")
        .args(["policy", pkg_name])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut installed_version: Option<String> = None;
    let mut in_installed_block = false;
    for line in stdout.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("***") {
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if parts.len() >= 2 {
                installed_version = Some(parts[1].to_string());
                in_installed_block = true;
                continue;
            }
        }
        if in_installed_block {
            if trimmed.is_empty() {
                break;
            }
            if !line.starts_with(' ') && !line.starts_with('\t') {
                break;
            }
            for token in trimmed.split_whitespace() {
                if token.contains("ppa.launchpad") {
                    if let Some(source_value) = extract_ppa_source_from_url(token) {
                        if let Some(version) = installed_version.clone() {
                            return Some((version, source_value));
                        }
                    }
                }
            }
        }
    }
    None
}

fn is_command_in_path(cmd: &str) -> bool {
    if cmd.is_empty() {
        return false;
    }
    let paths = match env::var_os("PATH") {
        Some(p) => p,
        None => return false,
    };
    for path in env::split_paths(&paths) {
        let candidate = path.join(cmd);
        if candidate.is_file() {
            return true;
        }
    }
    false
}

fn search_packages(query: &str) -> Vec<SearchResult> {
    let output = Command::new("apt-cache").args(["search", query]).output();
    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut results = Vec::new();
    let query_lc = query.to_lowercase();
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some((name, desc)) = line.split_once(" - ") {
            let name = name.trim().to_string();
            let description = desc.trim().to_string();
            let score = rank_search_result(&name, &description, &query_lc);
            results.push(SearchResult {
                name,
                description,
                score,
            });
        } else {
            let name = line.to_string();
            let score = rank_search_result(&name, "", &query_lc);
            results.push(SearchResult {
                name,
                description: String::new(),
                score,
            });
        }
    }
    results.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.name.cmp(&b.name)));
    results.truncate(25);
    results
}

fn snapshot_installed_packages() -> HashSet<String> {
    let output = Command::new("dpkg-query")
        .args(["-W", "-f=${Package}\\n"])
        .output();
    let Ok(output) = output else {
        return HashSet::new();
    };
    if !output.status.success() {
        return HashSet::new();
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect()
}

fn cleanup_introducted_packages_stream(
    app_item: &InstalledApp,
    password: &str,
    tx: &mpsc::Sender<CommandEvent>,
) {
    let send = |line: String, tx: &mpsc::Sender<CommandEvent>| {
        let _ = tx.send(CommandEvent::Line(line));
    };

    let mut introduced_packages: Vec<String> = app_item.introduced_packages.clone();
    introduced_packages.sort();
    send("[cleanup] introduced_packages:\n".to_string(), tx);
    for pkg in &introduced_packages {
        send(format!("  {pkg}\n"), tx);
    }

    let autoremove_candidates = snapshot_autoremove_candidates();
    let mut autoremove_list: Vec<String> = autoremove_candidates.iter().cloned().collect();
    autoremove_list.sort();
    send("[cleanup] autoremove_candidates:\n".to_string(), tx);
    for pkg in &autoremove_list {
        send(format!("  {pkg}\n"), tx);
    }

    let mut introduced: HashSet<String> = introduced_packages.iter().cloned().collect();
    let mut candidates: Vec<String> = introduced
        .drain()
        .filter(|pkg| autoremove_candidates.contains(pkg))
        .collect();
    candidates.sort();

    send("[cleanup] removable_candidates:\n".to_string(), tx);
    for pkg in &candidates {
        send(format!("  {pkg}\n"), tx);
    }

    if candidates.is_empty() {
        send("[cleanup] removed: none\n".to_string(), tx);
        send("[cleanup] kept: none\n".to_string(), tx);
        send(
            "[cleanup] no removable dependencies found\n".to_string(),
            tx,
        );
        return;
    }

    let mut other_bundle_pkgs = HashSet::new();
    let db = InstalledDb::load();
    for app in db.apps.iter() {
        if app.app_id == app_item.app_id {
            continue;
        }
        for pkg in &app.introduced_packages {
            other_bundle_pkgs.insert(pkg.clone());
        }
    }

    let mut removable: Vec<String> = Vec::new();
    let mut kept: Vec<(String, String)> = Vec::new();
    for pkg in candidates {
        if other_bundle_pkgs.contains(&pkg) {
            kept.push((pkg, "in another AIOS bundle".to_string()));
            continue;
        }
        if package_has_reverse_deps(&pkg) {
            kept.push((pkg, "required by another package".to_string()));
            continue;
        }
        removable.push(pkg);
    }

    if removable.is_empty() {
        send("[cleanup] removed: none\n".to_string(), tx);
    } else {
        send("[cleanup] removed:\n".to_string(), tx);
        for pkg in &removable {
            send(format!("  {pkg}\n"), tx);
        }
        send(
            format!(
                "ℹ AIOS: Removing introduced deps: {}\n",
                removable.join(", ")
            ),
            tx,
        );
        let mut argv: Vec<String> = Vec::with_capacity(removable.len() + 4);
        argv.push("apt-get".to_string());
        argv.push("remove".to_string());
        argv.push("--purge".to_string());
        argv.push("-y".to_string());
        for pkg in &removable {
            argv.push(pkg.clone());
        }
        let label = format!("apt-get remove --purge -y {}", removable.join(" "));
        match run_sudo_command_stream(&argv, password, &label, true, tx) {
            Ok(code) => {
                if code != 0 {
                    send("✘ AIOS: Dependency cleanup failed.\n".to_string(), tx);
                } else {
                    send("✔ AIOS: Dependency cleanup completed.\n".to_string(), tx);
                }
            }
            Err(e) => {
                send(format!("✘ AIOS: Dependency cleanup failed: {e}\n"), tx);
            }
        }
    }

    if kept.is_empty() {
        send("[cleanup] kept: none\n".to_string(), tx);
    } else {
        send("[cleanup] kept:\n".to_string(), tx);
        for (pkg, reason) in &kept {
            send(format!("  {pkg} ({reason})\n"), tx);
        }
    }
}

fn snapshot_autoremove_candidates() -> HashSet<String> {
    let output = Command::new("apt-get").args(["-s", "autoremove"]).output();
    let Ok(output) = output else {
        return HashSet::new();
    };
    if !output.status.success() {
        return HashSet::new();
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut candidates = HashSet::new();
    let mut in_removed_block = false;
    for line in stdout.lines() {
        if line.contains("The following packages will be REMOVED:") {
            in_removed_block = true;
            if let Some(rest) = line.split("REMOVED:").nth(1) {
                for pkg in rest.trim().split_whitespace() {
                    let norm = normalize_pkg_name(pkg);
                    if !norm.is_empty() {
                        candidates.insert(norm);
                    }
                }
            }
            continue;
        }
        if in_removed_block {
            if line.trim().is_empty() {
                break;
            }
            if !line.starts_with(' ') && !line.starts_with('\t') {
                break;
            }
            for pkg in line.trim().split_whitespace() {
                let norm = normalize_pkg_name(pkg);
                if !norm.is_empty() {
                    candidates.insert(norm);
                }
            }
            continue;
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with("Remv ") {
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if parts.len() > 1 {
                let norm = normalize_pkg_name(parts[1]);
                if !norm.is_empty() {
                    candidates.insert(norm);
                }
            }
        }
    }
    candidates
}

fn normalize_pkg_name(raw: &str) -> String {
    raw.trim().trim_end_matches('*').trim().to_string()
}

fn default_downloads_dir() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let downloads = PathBuf::from(home).join("Downloads");
    if downloads.is_dir() {
        downloads
    } else {
        PathBuf::from(env::var("HOME").unwrap_or_else(|_| ".".to_string()))
    }
}

pub(crate) fn is_supported_file(path: &Path) -> bool {
    let file_name_lower = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    if ext == "appimage" || ext == "flatpak" || ext == "flatpakref" || ext == "exe" {
        return true;
    }
    if ext == "deb" {
        return true;
    }
    if ext == "tar"
        || file_name_lower.ends_with(".tar.gz")
        || file_name_lower.ends_with(".tgz")
        || file_name_lower.ends_with(".tar.xz")
        || file_name_lower.ends_with(".tar.bz2")
    {
        return true;
    }
    false
}

fn extract_percent(line: &str) -> Option<u8> {
    let bytes = line.as_bytes();
    let mut idx = bytes.len();
    while idx > 0 {
        idx -= 1;
        if bytes[idx] == b'%' {
            let mut start = idx;
            while start > 0 && bytes[start - 1].is_ascii_digit() {
                start -= 1;
            }
            if start == idx {
                return None;
            }
            let num = &line[start..idx];
            if let Ok(val) = num.parse::<u8>() {
                return Some(val);
            }
            return None;
        }
    }
    None
}

fn parse_count_before(line_lc: &str, phrase: &str) -> Option<u32> {
    let pos = line_lc.find(phrase)?;
    let bytes = line_lc.as_bytes();
    let mut end = pos;
    while end > 0 && !bytes[end - 1].is_ascii_digit() {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && bytes[start - 1].is_ascii_digit() {
        start -= 1;
    }
    if start == end {
        return None;
    }
    line_lc[start..end].parse::<u32>().ok()
}

fn compute_percent(done: u32, total: Option<u32>) -> Option<u8> {
    let total = total?;
    if total == 0 {
        return None;
    }
    let pct = ((done.min(total) * 100) / total) as u8;
    Some(pct)
}

fn package_has_reverse_deps(pkg: &str) -> bool {
    let output = Command::new("apt-cache")
        .args(["rdepends", "--installed", pkg])
        .output();
    let Ok(output) = output else {
        return true;
    };
    if !output.status.success() {
        return true;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let target = normalize_pkg_name(pkg);
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("Reverse Depends:") {
            continue;
        }
        let norm = normalize_pkg_name(trimmed);
        if norm.is_empty() {
            continue;
        }
        if norm == target {
            continue;
        }
        return true;
    }
    false
}

fn rank_search_result(name: &str, description: &str, query_lc: &str) -> i32 {
    let name_lc = name.to_lowercase();
    let desc_lc = description.to_lowercase();
    let mut score = 0;

    if name_lc == query_lc {
        score += 1000;
    } else if name_lc.starts_with(query_lc) {
        score += 700;
    } else if name_lc.contains(query_lc) {
        score += 400;
    } else if desc_lc.contains(query_lc) {
        score += 100;
    }

    if name_lc.starts_with("lib") {
        score -= 120;
    }
    if name_lc.ends_with("-dev") {
        score -= 120;
    }
    if name_lc.ends_with("-dbg") {
        score -= 120;
    }
    if name_lc.ends_with("-doc") {
        score -= 80;
    }
    if name_lc.ends_with("-common")
        || name_lc.ends_with("-data")
        || name_lc.ends_with("-core")
        || name_lc.ends_with("-utils")
    {
        score -= 40;
    }

    score
}
