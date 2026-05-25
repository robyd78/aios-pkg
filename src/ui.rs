use std::{
    collections::BTreeSet,
    fs,
    io::{self},
    path::PathBuf,
    process::Command,
    time::{Duration, Instant},
};

use crossterm::{
    event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Clear, Paragraph},
    Terminal,
};

use crate::{
    app::{append_debug_log, App, InputMode, UiMode},
    features::aisa::view as aisa_view,
    features::apps::{discover_system_apps, DiscoveredApp, DiscoveredSource, DiscoveryStats},
    features::installer::Backend,
    features::repos::{RepoListItem, RepoRemoveImpact},
    features::settings::view as settings_view,
    features::shortcuts::view as shortcuts_view,
    features::updates::UpdateAction,
    features::usb::{view as usb_view, UsbScreen},
    features::wayfire_settings::view as wayfire_settings_view,
    hub::launch::LaunchRequest,
    hub::modal::{is_modal_mode, kind_for_mode, HubModalKind},
    hub::router::TopTab,
    hub::shell::{
        danger_block, danger_bold_style, danger_style, enter_selected_module, info_bold_style,
        info_style, modal_block, muted_text_style, preview_selected_module, primary_text_style,
        render_shell_frame, shell_panel_block, shell_panel_block_with_border, success_bold_style,
        success_style, warning_bold_style, warning_style, HubModule, ModuleEntryResult, ShellFocus,
    },
    model::installed_db::InstalledDb,
    model::ppa_db::PpaDb,
    services::{
        aisa_context::AisaRuntimeContext,
        bluetooth::BluetoothService,
        launcher::{desktop_entry_nodisplay, is_aios_launcher_path},
        power::PowerService,
    },
};

#[derive(Clone)]
enum InstalledListItem {
    Section(String),
    ManagedApp(crate::model::installed_app::InstalledApp),
    SystemApp(DiscoveredApp),
}

struct SystemAppsResult {
    apps: Vec<DiscoveredApp>,
    stats: DiscoveryStats,
    elapsed_ms: u128,
}

pub fn run(file: Option<PathBuf>, launch: LaunchRequest) -> io::Result<()> {
    append_debug_log("[run-start]");
    std::panic::set_hook(Box::new(|info| {
        append_debug_log(&format!("[panic] {info}"));
    }));
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableBracketedPaste)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run_app(&mut terminal, file, launch);

    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        DisableBracketedPaste,
        LeaveAlternateScreen
    )?;
    terminal.show_cursor()?;

    append_debug_log("[run-end]");
    res
}

fn run_app(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    file: Option<PathBuf>,
    launch: LaunchRequest,
) -> io::Result<()> {
    append_debug_log("[run-app-start]");
    let mut app = App::new(file);
    let _power_watcher = match PowerService::spawn_upower_change_watcher(app.app_event_sender()) {
        Ok(handle) => Some(handle),
        Err(err) => {
            append_debug_log(&format!("[power-watch] UPower watcher unavailable: {err}"));
            None
        }
    };
    append_debug_log("[bluetooth-watch] start requested");
    let _bluetooth_watcher =
        match BluetoothService::spawn_bluez_change_watcher(app.app_event_sender()) {
            Ok(handle) => {
                append_debug_log("[bluetooth-watch] watcher started");
                Some(handle)
            }
            Err(err) => {
                append_debug_log(&format!(
                    "[bluetooth-watch] BlueZ watcher unavailable: {err}"
                ));
                None
            }
        };
    if app.file.is_none() {
        crate::hub::launch::apply_launch_request(&mut app, launch);
    }
    let mut system_apps_task: Option<std::sync::mpsc::Receiver<SystemAppsResult>> = None;

    loop {
        append_debug_log(&format!(
            "[loop] mode={:?} tab={:?} last_install_mode={:?} last_success={:?} post_install_success={} backend={:?} file_mode={}",
            app.mode,
            app.shell.current_tab,
            app.last_install_mode,
            app.last_success,
            app.post_install_success,
            app.backend,
            app.file.is_some()
        ));
        if matches!(app.mode, UiMode::Installing | UiMode::Updating) {
            app.install_spinner.tick();
        }

        if app.install_in_progress || app.install_task.is_some() {
            app.poll_install_events();
        }

        if app.uninstall_in_progress || app.uninstall_task.is_some() {
            app.poll_uninstall_events();
        }

        if app.repos.in_progress || app.repo_task.is_some() {
            app.poll_repo_events();
        }

        if app.updates.in_progress || app.update_task.is_some() {
            append_debug_log(&format!(
                "[update-poll-trigger] mode={:?} in_progress={} task_present={}",
                app.mode,
                app.updates.in_progress,
                app.update_task.is_some()
            ));
            app.poll_update_events();
        }
        app.usb.tick();
        if app.shell.active_module == HubModule::Settings {
            if let Some(status) = app.settings.tick() {
                app.status = status;
            }
        }
        if app.shell.active_module == HubModule::Aisa {
            let context = aisa_runtime_context(&app);
            app.aisa.set_runtime_context(context);
            if let Some(status) = app.aisa.tick() {
                app.status = status;
            }
        }
        if app.shell.active_module == HubModule::Shortcuts {
            if let Some(status) = app.shortcuts.tick() {
                app.status = status;
            }
        }
        app.drain_app_events();
        if matches!(app.mode, UiMode::InstalledListLoading) {
            app.install_spinner.tick();
        }
        if app.mode != UiMode::PackagePrompt
            && app.mode != UiMode::Updating
            && !is_modal_mode(app.mode)
        {
            app.input_mode = InputMode::Nav;
        }
        if app.shell.current_tab == TopTab::Install
            && !matches!(
                app.mode,
                UiMode::InstalledList
                    | UiMode::InstalledListLoading
                    | UiMode::UninstallChoice
                    | UiMode::Done
                    | UiMode::Installing
                    | UiMode::Updating
                    | UiMode::SudoPrompt
                    | UiMode::LauncherPrompt
                    | UiMode::FilePicker
                    | UiMode::ReposList
                    | UiMode::ReposAddPrompt
                    | UiMode::ReposRemoveConfirm
                    | UiMode::UpdatesConfirmAll
                    | UiMode::UpdatesList
            )
        {
            app.last_install_mode = app.mode;
        }

        if matches!(
            app.mode,
            UiMode::InstalledList | UiMode::InstalledListLoading
        ) {
            ensure_managed_apps_cache(&mut app);
        }
        if matches!(app.mode, UiMode::ReposList | UiMode::ReposRemoveConfirm) {
            ensure_repos_cache(&mut app);
        }

        if matches!(app.mode, UiMode::InstalledListLoading) {
            if app.apps.system_loading_primed {
                app.apps.system_loading_primed = false;
                if system_apps_task.is_none() && !app.apps.system_cache_valid {
                    let (existing_paths, existing_packages) =
                        managed_app_identity_sets(&app.apps.managed_cache);
                    let (tx, rx) = std::sync::mpsc::channel();
                    system_apps_task = Some(rx);
                    std::thread::spawn(move || {
                        let start = Instant::now();
                        let (apps_found, stats) =
                            discover_system_apps(&existing_paths, &existing_packages);
                        let elapsed_ms = start.elapsed().as_millis();
                        let _ = tx.send(SystemAppsResult {
                            apps: apps_found,
                            stats,
                            elapsed_ms,
                        });
                    });
                }
            }
            if let Some(rx) = &system_apps_task {
                if let Ok(result) = rx.try_recv() {
                    app.apps.system_cache = result.apps;
                    app.apps.system_cache_valid = true;
                    app.push_logs(&format!(
                        "[debug] system app discovery refresh: {}ms\n",
                        result.elapsed_ms
                    ));
                    app.push_logs(&format!(
                        "[debug] system app discovery: scanned {} | accepted {} | skipped existing {} | skipped hidden/nodisplay {} | skipped type {} | skipped parse {}\n",
                        result.stats.scanned,
                        result.stats.accepted,
                        result.stats.skipped_existing,
                        result.stats.skipped_hidden,
                        result.stats.skipped_type,
                        result.stats.skipped_parse
                    ));
                    app.mode = UiMode::InstalledList;
                    system_apps_task = None;
                }
            }
        }

        terminal.draw(|f| {
            let size = f.area();

            let current_modal = kind_for_mode(app.mode);
            let is_list_mode = matches!(
                app.mode,
                UiMode::InstalledList | UiMode::InstalledListLoading | UiMode::ReposList
            );
            let shell_layout = render_shell_frame(f, &app, shell_footer_hint(&app));
            if app.shell.active_module == HubModule::UsbTool {
                usb_view::render(f, shell_layout.workspace, &app.usb);
                return;
            }
            if app.shell.active_module == HubModule::Settings {
                settings_view::render(f, shell_layout.workspace, &app.settings);
                return;
            }
            if app.shell.active_module == HubModule::Aisa {
                aisa_view::render(f, shell_layout.workspace, &app.aisa);
                return;
            }
            if app.shell.active_module == HubModule::Shortcuts {
                shortcuts_view::render(f, shell_layout.workspace, &app.shortcuts);
                return;
            }
            if app.shell.active_module == HubModule::WayfireSettings {
                wayfire_settings_view::render(f, shell_layout.workspace, &app.wayfire_settings);
                return;
            }
            if app.shell.active_module == HubModule::Exit {
                let lines = vec![
                    Line::from(Span::styled("Exit AIOS Hub", warning_bold_style())),
                    Line::from(""),
                    Line::from("Use Enter or → to open the exit confirmation."),
                    Line::from("Use Esc or ← to return to the Hub sidebar."),
                ];
                let block = Paragraph::new(lines).block(shell_panel_block(" Exit "));
                f.render_widget(block, shell_layout.workspace);
                return;
            }
            if app.shell.active_module != HubModule::Installer {
                let lines = vec![
                    Line::from(Span::styled(
                        format!("{} is planned.", app.shell.active_module.label()),
                        info_bold_style(),
                    )),
                    Line::from(""),
                    Line::from(Span::styled(
                        "This Hub module is scaffolded in the sidebar but not implemented yet.",
                        muted_text_style(),
                    )),
                ];
                let block = Paragraph::new(lines).block(shell_panel_block(" Module Preview "));
                f.render_widget(block, shell_layout.workspace);
                return;
            }
            let layout = if is_list_mode {
                Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([Constraint::Min(8)])
                    .split(shell_layout.workspace)
            } else {
                Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([Constraint::Length(11), Constraint::Min(5)])
                    .split(shell_layout.workspace)
            };

            // Info area
            match app.mode {
                UiMode::PackagePrompt => {
                    // Package name input prompt
                    let mut lines: Vec<Line> = Vec::new();
                    lines.push(Line::from(Span::styled(
                        "Install by package name",
                        info_bold_style(),
                    )));
                    lines.push(Line::from(""));
                    lines.push(Line::from(
                        "Enter the name of a package to install via apt.",
                    ));
                    lines.push(Line::from(""));
                    lines.push(Line::from("Example: htop, yazi, neofetch"));
                    lines.push(Line::from(""));
                    lines.push(Line::from("Package name:"));
                    lines.push(Line::from(app.installer.package_name_input.clone()));
                    lines.push(Line::from(""));
                    lines.push(Line::from(
                        "Keys: Enter = simulate install   / = search   i = insert   Esc = nav/quit   Ctrl+L/F1/Tab = apps   h/l or ←/→ = tabs",
                    ));

                    let info = Paragraph::new(lines).block(shell_panel_block(" AIOS INSTALLER "));
                    f.render_widget(info, layout[0]);
                }
                UiMode::InstalledList => {
                    let items = build_current_installed_list_items(&app);
                    app.apps.list_len = items.len();

                    if let Some(target) = app.pending_select_app_id.take() {
                        if let Some(idx) = items.iter().position(|item| match item {
                            InstalledListItem::ManagedApp(app_item) => app_item.app_id == target,
                            _ => false,
                        }) {
                            app.apps.list_index = idx;
                        }
                    }

                    if !items.is_empty() && app.apps.list_index >= items.len() {
                        app.apps.list_index = 0;
                    }

                    let list_layout = Layout::default()
                        .direction(Direction::Vertical)
                        .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
                        .split(layout[0]);
                    let list_area = list_layout[0];
                    let details_area = list_layout[1];

                    let max_visible = list_area.height.saturating_sub(2) as usize;
                    if app.apps.list_index < app.apps.list_scroll {
                        app.apps.list_scroll = app.apps.list_index;
                    } else if app.apps.list_index >= app.apps.list_scroll + max_visible {
                        app.apps.list_scroll = app
                            .apps
                            .list_index
                            .saturating_sub(max_visible.saturating_sub(1));
                    }

                    let mut lines: Vec<Line> = Vec::new();
                    let start = app.apps.list_scroll;
                    let end = std::cmp::min(items.len(), start + max_visible);
                    for (idx, item) in items.iter().enumerate().take(end).skip(start) {
                        let prefix = if idx == app.apps.list_index {
                            "> "
                        } else {
                            "  "
                        };
                        match item {
                            InstalledListItem::Section(title) => {
                                let style = warning_bold_style();
                                lines.push(Line::from(Span::styled(
                                    format!("{prefix}{title}"),
                                    style,
                                )));
                            }
                            InstalledListItem::ManagedApp(app_item) => {
                                let name = if app_item.display_name.is_empty() {
                                    app_item.app_id.as_str()
                                } else {
                                    app_item.display_name.as_str()
                                };
                                let app_type = match app_item.source {
                                    crate::model::install_profile::InstallSource::AptName => "apt",
                                    crate::model::install_profile::InstallSource::DebFile => "deb",
                                    crate::model::install_profile::InstallSource::FlatpakFile => {
                                        "flatpak"
                                    }
                                    crate::model::install_profile::InstallSource::AppImage => {
                                        "appimage"
                                    }
                                    crate::model::install_profile::InstallSource::Tarball => {
                                        "tarball"
                                    }
                                    crate::model::install_profile::InstallSource::WineExe => "wine",
                                };
                                let launcher_state = launcher_state_label(app_item);
                                let trust = trust_label(app_item);
                                let line = if let Some(version) =
                                    app_item.installed_version.as_deref()
                                {
                                    format!(
                                        "{prefix}{} | {} | v:{} | trust:{trust} | launcher:{launcher_state}",
                                        name, app_type, version
                                    )
                                } else {
                                    format!(
                                        "{prefix}{} | {} | trust:{trust} | launcher:{launcher_state}",
                                        name, app_type
                                    )
                                };
                                lines.push(Line::from(line));
                            }
                            InstalledListItem::SystemApp(app_item) => {
                                let app_type = match app_item.source {
                                    DiscoveredSource::SystemPackage => "system-deb",
                                    DiscoveredSource::Flatpak => "flatpak",
                                    DiscoveredSource::AppImage => "appimage",
                                    DiscoveredSource::LocalDesktop => "local-desktop",
                                };
                                let line = if let Some(pkg) = app_item.package_name.as_deref() {
                                    format!("{prefix}{} | {} | {pkg}", app_item.name, app_type)
                                } else {
                                    format!("{prefix}{} | {}", app_item.name, app_type)
                                };
                                lines.push(Line::from(line));
                            }
                        }
                    }

                    lines.push(Line::from(""));
                    lines.push(Line::from(
                        "Keys: Up/Down = navigate   d = uninstall   Esc/q = back",
                    ));

                    let info = Paragraph::new(lines).block(shell_panel_block(" Installed Apps "));
                    f.render_widget(info, list_area);

                    let mut details: Vec<Line> = Vec::new();
                    match items.get(app.apps.list_index) {
                        Some(InstalledListItem::ManagedApp(app_item)) => {
                            let name = if app_item.display_name.is_empty() {
                                app_item.app_id.as_str()
                            } else {
                                app_item.display_name.as_str()
                            };
                            let version = app_item.installed_version.as_deref().unwrap_or("-");
                            let strategy = match app_item.update_strategy {
                                crate::model::installed_app::UpdateStrategy::AptManaged => "apt",
                                crate::model::installed_app::UpdateStrategy::ManualDeb => "deb",
                                crate::model::installed_app::UpdateStrategy::Unknown => "unknown",
                            };
                            let trust = trust_label(app_item);
                            let launcher_state = launcher_state_label(app_item);
                            details.push(Line::from(format!("Name: {name}")));
                            details.push(Line::from(format!("Source: {:?}", app_item.source)));
                            details.push(Line::from(format!("Package: {}", app_item.app_id)));
                            details.push(Line::from(format!("Version: {version}")));
                            details.push(Line::from(format!("Update: {strategy}")));
                            details.push(Line::from(format!("Trust: {trust}")));
                            details.push(Line::from(format!(
                                "Launcher state: {launcher_state}"
                            )));
                            details.push(Line::from(format!(
                                "Launcher: {}",
                                sanitize_field(app_item.launcher_path.as_deref())
                            )));
                            details.push(Line::from(format!(
                                "Icon: {}",
                                sanitize_field(app_item.icon_path.as_deref())
                            )));
                            details.push(Line::from("Managed: yes"));
                        }
                        Some(InstalledListItem::SystemApp(app_item)) => {
                            let source = match app_item.source {
                                DiscoveredSource::SystemPackage => "system package",
                                DiscoveredSource::Flatpak => "flatpak",
                                DiscoveredSource::AppImage => "appimage",
                                DiscoveredSource::LocalDesktop => "local desktop app",
                            };
                            details.push(Line::from(format!("Name: {}", app_item.name)));
                            details.push(Line::from(format!("Source: {source}")));
                            details.push(Line::from(format!(
                                "Package: {}",
                                sanitize_field(app_item.package_name.as_deref())
                            )));
                            details.push(Line::from(format!(
                                "Desktop: {}",
                                sanitize_field(Some(app_item.desktop_path.to_string_lossy().as_ref()))
                            )));
                            details.push(Line::from(format!(
                                "Exec: {}",
                                sanitize_field(app_item.exec.as_deref())
                            )));
                            details.push(Line::from("Detected: yes"));
                        }
                        Some(InstalledListItem::Section(title)) => {
                            details.push(Line::from(title.clone()));
                            details.push(Line::from("Select an item to view details."));
                        }
                        None => {
                            details.push(Line::from("No selection."));
                        }
                    }

                    let details_width = details_area.width.saturating_sub(2) as usize;
                    let padded_details: Vec<Line> = details
                        .into_iter()
                        .map(|line| {
                            let content = line.to_string();
                            Line::from(pad_render_line(&content, details_width))
                        })
                        .collect();

                    f.render_widget(Clear, details_area);
                    let details_panel =
                        Paragraph::new(padded_details).block(shell_panel_block(" Details "));
                    f.render_widget(details_panel, details_area);
                }
                UiMode::ReposOverview => {
                    let lines = vec![
                        Line::from("System repository controls will expand here."),
                        Line::from(""),
                        Line::from("PPA management now lives on the PPAs tab."),
                        Line::from("Use → to move to Updates or PPAs."),
                    ];
                    let info = Paragraph::new(lines).block(shell_panel_block(" Repos "));
                    f.render_widget(info, layout[0]);
                }
                UiMode::ReposList => {
                    let total = app.repos.list_items.len();
                    if app.repos.list_index >= total && total > 0 {
                        app.repos.list_index = 0;
                    }
                    if let Some(focus) = app.repos.focus_source.take() {
                        if let Some((idx, _)) = app
                            .repos
                            .list_items
                            .iter()
                            .enumerate()
                            .find(|(_, entry)| !entry.is_system && entry.source_value == focus)
                        {
                            app.repos.list_index = idx;
                        }
                    }

                    let max_visible = layout[0].height.saturating_sub(2) as usize;
                    if app.repos.list_index < app.repos.list_scroll {
                        app.repos.list_scroll = app.repos.list_index;
                    } else if app.repos.list_index >= app.repos.list_scroll + max_visible {
                        app.repos.list_scroll = app
                            .repos
                            .list_index
                            .saturating_sub(max_visible.saturating_sub(1));
                    }

                    let mut lines: Vec<Line> = Vec::new();
                    let start = app.repos.list_scroll;
                    let end = std::cmp::min(total, start + max_visible);
                    for (idx, entry) in app
                        .repos
                        .list_items
                        .iter()
                        .enumerate()
                        .take(end)
                        .skip(start)
                    {
                        let prefix = if idx == app.repos.list_index { "> " } else { "  " };
                        if entry.is_system && (entry.source_value.starts_with("AIOS-managed PPAs")
                            || entry.source_value.starts_with("System PPAs (detected)")
                            || entry.source_value == "No PPAs added by AIOS."
                            || entry.source_value == "None detected.")
                        {
                            let style = Style::default()
                                .fg(Color::Yellow)
                                .add_modifier(Modifier::BOLD);
                            lines.push(Line::from(Span::styled(
                                format!("{prefix}{}", entry.source_value),
                                style,
                            )));
                        } else {
                            let status = if entry.enabled { "enabled" } else { "disabled" };
                            let tag = if entry.is_system { "system" } else { "aios" };
                            if entry.is_system {
                                lines.push(Line::from(format!(
                                    "{prefix}{}  ({status}, {tag})",
                                    entry.source_value
                                )));
                            } else {
                                let count = entry.installed_count.unwrap_or(0);
                                lines.push(Line::from(format!(
                                    "{prefix}{}  ({status}, {tag}, pkgs:{count})",
                                    entry.source_value
                                )));
                            }
                        }
                    }

                    lines.push(Line::from(""));
                    lines.push(Line::from(
                        "Keys: a = add   r = remove   Esc = back",
                    ));

                    let info = Paragraph::new(lines).block(shell_panel_block(" PPAs "));
                    f.render_widget(info, layout[0]);
                }
                UiMode::Updates => {
                    let mut lines: Vec<Line> = Vec::new();
                    if app.updates.in_progress
                        && matches!(app.updates.action, Some(UpdateAction::Check))
                    {
                        lines.push(Line::from(Span::styled(
                            format!(" {} Updating list…", app.install_spinner.frame()),
                            warning_bold_style(),
                        )));
                    } else if let Some(err) = &app.updates.last_error {
                        lines.push(Line::from(Span::styled(
                            err.clone(),
                            danger_style(),
                        )));
                    } else if app.updates.checked {
                        let count = app.updates.packages.len();
                        lines.push(Line::from(format!(
                            "There are {count} packages that can be updated."
                        )));
                    } else {
                        lines.push(Line::from("No update check has been run in this session."));
                    }
                    lines.push(Line::from(""));
                    lines.push(Line::from("Press Enter or r to check for updates."));
                    lines.push(Line::from("Press u to review packages after a check completes."));
                    let info = Paragraph::new(lines).block(shell_panel_block(" Updates "));
                    f.render_widget(info, layout[0]);
                }
                UiMode::InstalledListLoading => {
                    let mut lines: Vec<Line> = Vec::new();
                    lines.push(Line::from(Span::styled(
                        format!(" {} Loading installed apps… ", app.install_spinner.frame()),
                        warning_bold_style(),
                    )));
                    lines.push(Line::from(""));
                    lines.push(Line::from("Please wait while system apps are discovered."));

                    let info = Paragraph::new(lines).block(shell_panel_block(" Installed Apps "));
                    f.render_widget(info, layout[0]);
                }
                _ => {
                    // Existing package info panel
                    let deps_block = if !app.installer.missing_deps.is_empty() {
                        format!(
                            "Missing dependencies:\n  - {}",
                            app.installer.missing_deps.join("\n  - ")
                        )
                    } else {
                        "Missing dependencies: none".to_string()
                    };

                    let will_block = if !app.installer.will_install.is_empty() {
                        format!(
                            "Will install:\n  - {}",
                            app.installer.will_install.join("\n  - ")
                        )
                    } else {
                        "(Simulation: no additional packages)".to_string()
                    };

                    let safe_line = if app.installer.safe_to_install {
                        Span::styled(
                            "Safe to install ✓",
                            success_bold_style(),
                        )
                    } else {
                        Span::styled(
                            "Unsafe to install ✗",
                            danger_bold_style(),
                        )
                    };

                    let file_display = match &app.file {
                        Some(p) => p.display().to_string(),
                        None => app.installer.install_target.clone(),
                    };

                    let info_lines = vec![
                        Line::from(format!("Target: {}", file_display)),
                        Line::from(format!("Package: {}", app.meta.package)),
                        Line::from(format!("Version: {}", app.meta.version)),
                        Line::from(format!("Arch: {}", app.meta.architecture)),
                        Line::from(""),
                        Line::from(will_block),
                        Line::from(""),
                        Line::from(deps_block),
                        Line::from(""),
                        Line::from(safe_line),
                        Line::from(""),
                        Line::from(app.status.clone()),
                        Line::from(
                            "Keys: [Enter]/i = install   / = search   Ctrl+L/F1/Tab = apps   h/l or ←/→ = tabs   Esc = back   q = quit",
                        ),
                    ];

                    let info = Paragraph::new(info_lines).block(shell_panel_block(" Package Info "));
                    f.render_widget(info, layout[0]);
                }
            }

            // Output with state-aware title & colour
            let (out_title, out_color) = match (app.mode, app.last_success) {
                (UiMode::Installing, _) => (
                    format!(" {} Installing… ", app.install_spinner.frame()),
                    Color::Yellow,
                ),
                (UiMode::Updating, _) => (
                    format!(" {} Updating… ", app.install_spinner.frame()),
                    Color::Yellow,
                ),
                (UiMode::Done, Some(true)) => (" Output — ✅ Success ".to_string(), Color::Green),
                (UiMode::Done, Some(false)) => (" Output — ❌ Failed ".to_string(), Color::Red),
                _ => (" Output ".to_string(), Color::Cyan),
            };

            if !is_list_mode {
                let width = layout[1].width.saturating_sub(2) as usize;
                let mut lines: Vec<Line> = Vec::new();

                let mut header_count = 0;
                if matches!(app.mode, UiMode::Installing) && app.phase_label.is_some() && width > 0 {
                    header_count += 1;
                    let label = app.phase_label.as_deref().unwrap_or("Working");
                    let pct_value = app.phase_percent.or(app.derived_phase_percent);
                    let pct_text = pct_value
                        .map(|p| format!("{:>3}%", p))
                        .unwrap_or_else(|| " --%".to_string());
                    let bar_width = 16usize.min(width.saturating_sub(24).max(8));
                    let filled = pct_value
                        .map(|p| (bar_width * p as usize) / 100)
                        .unwrap_or(0);
                    let mut bar = String::with_capacity(bar_width + 2);
                    bar.push('[');
                    for i in 0..bar_width {
                        bar.push(if i < filled { '=' } else { ' ' });
                    }
                    bar.push(']');

                    let phase_style = match label {
                        "Reading database" => info_style(),
                        "Unpacking" | "Removing" => warning_style(),
                        "Setting up" | "Processing triggers" => success_style(),
                        _ => primary_text_style(),
                    };

                    let phase_line = format!("Phase: {label}  {pct_text}  {bar}");
                    lines.push(Line::from(Span::styled(
                        pad_render_line(&phase_line, width),
                        phase_style,
                    )));
                }

                if matches!(app.mode, UiMode::Done) && width > 0 {
                    header_count += 1;
                    let (text, style) = match app.last_success {
                        Some(true) => ("Result: Success", success_style()),
                        Some(false) => ("Result: Failed", danger_style()),
                        None => ("Result: —", muted_text_style()),
                    };
                    lines.push(Line::from(Span::styled(
                        pad_render_line(text, width),
                        style,
                    )));
                }

                let height = layout[1].height.saturating_sub(2) as usize;
                let output_height = height.saturating_sub(header_count);
                let filtered: Vec<&String> = app
                    .output_lines
                    .iter()
                    .filter(|line| !line.trim_start().starts_with("[debug]"))
                    .collect();
                let max_scroll = filtered.len().saturating_sub(output_height);
                app.output_view_height = output_height;
                app.output_max_scroll = max_scroll;
                if app.output_auto_scroll {
                    app.output_scroll = max_scroll;
                }
                if app.output_scroll > max_scroll {
                    app.output_scroll = max_scroll;
                }
                let visible = filtered
                    .iter()
                    .skip(app.output_scroll)
                    .take(output_height)
                    .map(|line| pad_render_line(line, width))
                    .collect::<Vec<_>>()
                    .into_iter()
                    .map(Line::from)
                    .collect::<Vec<_>>();

                lines.extend(visible);

                f.render_widget(Clear, layout[1]);
                let output = Paragraph::new(lines)
                    .block(shell_panel_block_with_border(out_title.as_str(), out_color));
                f.render_widget(output, layout[1]);
            }

            if app.search_active {
                let area = centered_rect(70, 60, size);
                let mut lines: Vec<Line> = Vec::new();
                lines.push(Line::from(Span::styled(
                    format!(" Search: {}", app.search_query),
                    warning_bold_style(),
                )));
                lines.push(Line::from(""));

                if app.search_query.trim().len() < 3 {
                    lines.push(Line::from("Type at least 3 characters to search."));
                } else if app.search_results.is_empty() {
                    lines.push(Line::from("No results."));
                } else {
                    let max_visible = area.height.saturating_sub(4) as usize;
                    if app.search_selected < app.search_scroll {
                        app.search_scroll = app.search_selected;
                    } else if app.search_selected >= app.search_scroll + max_visible {
                        app.search_scroll = app
                            .search_selected
                            .saturating_sub(max_visible.saturating_sub(1));
                    }
                    let start = app.search_scroll;
                    let end = std::cmp::min(app.search_results.len(), start + max_visible);
                    for (idx, item) in app.search_results.iter().enumerate().take(end).skip(start)
                    {
                        let prefix = if idx == app.search_selected { "> " } else { "  " };
                        let line = if item.description.is_empty() {
                            format!("{prefix}{}", item.name)
                        } else {
                            format!("{prefix}{} — {}", item.name, item.description)
                        };
                        let style = if idx == app.search_selected {
                            info_bold_style()
                        } else {
                            Style::default()
                        };
                        lines.push(Line::from(Span::styled(line, style)));
                    }
                }

                let block = Paragraph::new(lines).block(shell_panel_block(" Package Search "));
                f.render_widget(Clear, area);
                f.render_widget(block, area);
            }

            if matches!(current_modal, Some(HubModalKind::FilePicker)) {
                let area = centered_rect(80, 70, size);
                let mut lines: Vec<Line> = Vec::new();
                lines.push(Line::from(Span::styled(
                    format!("Directory: {}", app.file_picker_dir.display()),
                    warning_style(),
                )));
                lines.push(Line::from(""));

                if let Some(err) = &app.file_picker_error {
                    lines.push(Line::from(Span::styled(
                        err.clone(),
                        danger_style(),
                    )));
                } else if app.file_picker_entries.is_empty() {
                    lines.push(Line::from("No entries."));
                } else {
                    let max_visible = area.height.saturating_sub(6) as usize;
                    if app.file_picker_index < app.file_picker_scroll {
                        app.file_picker_scroll = app.file_picker_index;
                    } else if app.file_picker_index >= app.file_picker_scroll + max_visible {
                        app.file_picker_scroll = app
                            .file_picker_index
                            .saturating_sub(max_visible.saturating_sub(1));
                    }
                    let start = app.file_picker_scroll;
                    let end =
                        std::cmp::min(app.file_picker_entries.len(), start + max_visible);
                    for (idx, item) in app
                        .file_picker_entries
                        .iter()
                        .enumerate()
                        .take(end)
                        .skip(start)
                    {
                        let prefix = if idx == app.file_picker_index { "> " } else { "  " };
                        let label = if item.is_dir {
                            format!("{prefix}[D] {}", item.name)
                        } else {
                            format!("{prefix}    {}", item.name)
                        };
                        let style = if idx == app.file_picker_index {
                            info_bold_style()
                        } else {
                            Style::default()
                        };
                        lines.push(Line::from(Span::styled(label, style)));
                    }
                }

                lines.push(Line::from(""));
                lines.push(Line::from(
                    "Keys: Enter = open/select   Esc = cancel   Up/Down = navigate",
                ));

                let block = Paragraph::new(lines).block(shell_panel_block(" File Picker "));
                f.render_widget(Clear, area);
                f.render_widget(block, area);
            }

            // Sudo modal overlay
            if matches!(current_modal, Some(HubModalKind::SudoPrompt)) {
                let area = centered_rect(50, 30, size);

                let mut lines: Vec<Line> = Vec::new();
                let prompt = match app.sudo_action {
                    crate::app::SudoAction::Install => {
                        "AIOS needs your password to install this package."
                    }
                    crate::app::SudoAction::Uninstall => {
                        "AIOS needs your password to uninstall this package."
                    }
                    crate::app::SudoAction::RepoAdd => {
                        "AIOS needs your password to add this repository."
                    }
                    crate::app::SudoAction::RepoRemove => {
                        "AIOS needs your password to remove this repository."
                    }
                    crate::app::SudoAction::UpdateCheck => {
                        "AIOS needs your password to check for updates."
                    }
                    crate::app::SudoAction::UpdateAll => {
                        "AIOS needs your password to update packages."
                    }
                    crate::app::SudoAction::UpdateOne => {
                        "AIOS needs your password to update this package."
                    }
                };
                lines.push(Line::from(prompt));
                lines.push(Line::from(""));
                lines.push(Line::from("Password:"));

                let masked: String = "*".repeat(app.sudo_buffer.chars().count());
                lines.push(Line::from(masked));

                lines.push(Line::from(""));
                lines.push(Line::from("Enter: confirm   Esc: cancel   Backspace: delete"));

                if let Some(err) = &app.sudo_error {
                    lines.push(Line::from(""));
                    lines.push(Line::from(Span::styled(
                        err.clone(),
                        danger_style(),
                    )));
                }

                let block = Paragraph::new(lines).block(modal_block(" Sudo Password "));

                f.render_widget(Clear, area);
                f.render_widget(block, area);
            }

            if matches!(current_modal, Some(HubModalKind::UninstallChoice)) {
                let area = centered_rect(60, 35, size);
                let mut lines: Vec<Line> = Vec::new();
                lines.push(Line::from("Choose uninstall mode:"));
                lines.push(Line::from(""));
                let options = [
                    "Remove (uninstall package)",
                    "Purge (uninstall + purge package-managed config)",
                    "Cancel",
                ];
                for (idx, label) in options.iter().enumerate() {
                    let prefix = if idx == app.uninstall_choice_index {
                        "> "
                    } else {
                        "  "
                    };
                    lines.push(Line::from(format!("{prefix}{label}")));
                }
                lines.push(Line::from(""));
                lines.push(Line::from("Enter = select   Esc = cancel"));
                let block = Paragraph::new(lines).block(modal_block(" Uninstall "));
                f.render_widget(Clear, area);
                f.render_widget(block, area);
            }

            if matches!(current_modal, Some(HubModalKind::UpdatesList)) {
                let area = centered_rect(70, 70, size);
                let mut lines: Vec<Line> = Vec::new();
                let mut items: Vec<String> = Vec::new();
                items.push("Update All".to_string());
                for pkg in &app.updates.packages {
                    items.push(pkg.clone());
                }
                let total = items.len();
                if app.updates.list_index >= total {
                    app.updates.list_index = 0;
                }
                let max_visible = area.height.saturating_sub(4) as usize;
                if app.updates.list_index < app.updates.list_scroll {
                    app.updates.list_scroll = app.updates.list_index;
                } else if app.updates.list_index >= app.updates.list_scroll + max_visible {
                    app.updates.list_scroll = app
                        .updates
                        .list_index
                        .saturating_sub(max_visible.saturating_sub(1));
                }
                let start = app.updates.list_scroll;
                let end = std::cmp::min(total, start + max_visible);
                for (idx, item) in items.iter().enumerate().take(end).skip(start) {
                    let prefix = if idx == app.updates.list_index { "> " } else { "  " };
                    lines.push(Line::from(format!("{prefix}{item}")));
                }
                lines.push(Line::from(""));
                lines.push(Line::from("Enter = update selected   Esc = close"));
                let block = Paragraph::new(lines).block(modal_block(" Updates "));
                f.render_widget(Clear, area);
                f.render_widget(block, area);
            }

            if matches!(current_modal, Some(HubModalKind::UpdatesConfirmAll)) {
                let area = centered_rect(65, 35, size);
                let mut lines: Vec<Line> = Vec::new();
                lines.push(Line::from(Span::styled(
                    "⚠ Full system update",
                    danger_bold_style(),
                )));
                lines.push(Line::from(""));
                lines.push(Line::from(
                    "This will update all packages from configured repositories.",
                ));
                lines.push(Line::from(
                    "Proceed only if you are ready for system-wide changes.",
                ));
                lines.push(Line::from(""));
                lines.push(Line::from("y = confirm   n/Esc = cancel"));
                let block = Paragraph::new(lines).block(danger_block(" Confirm Update All "));
                f.render_widget(Clear, area);
                f.render_widget(block, area);
            }

            if matches!(current_modal, Some(HubModalKind::ExitConfirm)) {
                let area = centered_rect(45, 28, size);
                let lines = vec![
                    Line::from("Exit AIOS Hub and return to the terminal?"),
                    Line::from(""),
                    Line::from("Enter/y = exit   Esc/n = cancel"),
                ];
                let block = Paragraph::new(lines).block(danger_block(" Exit AIOS Hub "));
                f.render_widget(Clear, area);
                f.render_widget(block, area);
            }

            if matches!(current_modal, Some(HubModalKind::LauncherPrompt)) {
                let area = centered_rect(55, 30, size);
                let mut lines: Vec<Line> = Vec::new();
                lines.push(Line::from("Create a terminal launcher for this app?"));
                lines.push(Line::from(""));
                lines.push(Line::from("y = yes   n/Esc = no"));

                let block = Paragraph::new(lines).block(modal_block(" Launcher Choice "));
                f.render_widget(Clear, area);
                f.render_widget(block, area);
            }

            if matches!(current_modal, Some(HubModalKind::ReposAddPrompt)) {
                let area = centered_rect(60, 35, size);
                let mut lines: Vec<Line> = Vec::new();
                lines.push(Line::from("Add PPA (format: ppa:owner/name)"));
                lines.push(Line::from(""));
                lines.push(Line::from("This is a third-party repository."));
                lines.push(Line::from(""));
                lines.push(Line::from(format!("PPA: {}", app.repos.input)));
                lines.push(Line::from(""));
                lines.push(Line::from("Enter: confirm   Esc: cancel   Backspace: delete"));
                if let Some(err) = &app.repos.error {
                    lines.push(Line::from(""));
                    lines.push(Line::from(Span::styled(
                        err.clone(),
                        danger_style(),
                    )));
                }
                let block = Paragraph::new(lines).block(modal_block(" Add PPA "));
                f.render_widget(Clear, area);
                f.render_widget(block, area);
            }

            if matches!(current_modal, Some(HubModalKind::ReposRemoveConfirm)) {
                let area = centered_rect(60, 30, size);
                let mut lines: Vec<Line> = Vec::new();
                let name = app.repos.pending_remove.as_deref().unwrap_or("selected PPA");
                lines.push(Line::from(format!("Remove PPA '{name}' ?")));
                lines.push(Line::from(""));
                let impact = app.repos.pending_remove_impact.as_ref();
                let provenance_names = impact
                    .map(|impact| impact.provenance_names.as_slice())
                    .unwrap_or(&[]);
                let provenance_count = provenance_names.len();
                if provenance_count > 0 {
                    lines.push(Line::from(
                        "Warning: removing this PPA may leave these packages without updates.",
                    ));
                    lines.push(Line::from(
                        "This can make future maintenance unreliable.",
                    ));
                    lines.push(Line::from(format!(
                        "Recorded packages: {provenance_count}"
                    )));
                    let max_show = 6usize;
                    let mut shown = provenance_names.to_vec();
                    if shown.len() > max_show {
                        shown.truncate(max_show);
                    }
                    if !shown.is_empty() {
                        lines.push(Line::from(format!(
                            "Packages: {}",
                            shown.join(", ")
                        )));
                    }
                    if provenance_count > shown.len() {
                        lines.push(Line::from(format!(
                            "...and {} more",
                            provenance_count - shown.len()
                        )));
                    }
                    let empty = RepoRemoveImpact::default();
                    let impact = impact.unwrap_or(&empty);
                    let risk_total = impact.risky.len() + impact.unknown.len();
                    lines.push(Line::from(""));
                    lines.push(Line::from(format!(
                        "Rewind readiness: repairable={} risky={} unknown={}",
                        impact.repairable.len(),
                        impact.risky.len(),
                        impact.unknown.len()
                    )));
                    if risk_total > 0 {
                        lines.push(Line::from(
                            "Caution: some packages may not be safely repairable.",
                        ));
                    }
                    push_rewind_samples("repairable", &impact.repairable, &mut lines);
                    push_rewind_samples("risky", &impact.risky, &mut lines);
                    push_rewind_samples("unknown", &impact.unknown, &mut lines);
                    lines.push(Line::from("Package removal/repair is not yet implemented."));
                    lines.push(Line::from(""));
                } else {
                    lines.push(Line::from(
                        "No currently installed apps are associated with this PPA.",
                    ));
                    lines.push(Line::from(
                        "Removing it will remove the repository only.",
                    ));
                    lines.push(Line::from(""));
                }
                lines.push(Line::from("This does NOT remove installed packages."));
                lines.push(Line::from(""));
                lines.push(Line::from("y = confirm   n/Esc = cancel"));
                let block = Paragraph::new(lines).block(modal_block(" Remove PPA "));
                f.render_widget(Clear, area);
                f.render_widget(block, area);
            }

            if matches!(app.mode, UiMode::Done) {
                if let Some(source) = &app.repos.pending_review {
                    let area = centered_rect(64, 30, size);
                    let mut lines: Vec<Line> = Vec::new();
                    lines.push(Line::from(format!(
                        "No other confirmed packages remain for {source}"
                    )));
                    lines.push(Line::from(""));
                    lines.push(Line::from(
                        "Review/remove this PPA now? (No packages will be removed.)",
                    ));
                    lines.push(Line::from(""));
                    lines.push(Line::from("y = go to Repos   n/Esc = skip"));
                    let block = Paragraph::new(lines).block(modal_block(" PPA Review "));
                    f.render_widget(Clear, area);
                    f.render_widget(block, area);
                }
            }
        })?;

        if event::poll(Duration::from_millis(100))? {
            let event = event::read()?;
            if let Event::Paste(text) = event {
                if app.shell.focus == ShellFocus::Tool && app.shell.active_module == HubModule::Aisa
                {
                    app.status = app.aisa.handle_paste_text(&text);
                }
                continue;
            }
            if let Event::Key(key) = event {
                if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
                    append_debug_log("[exit-break] reason=CtrlC");
                    break;
                }
                if matches!(key.code, KeyCode::F(2)) {
                    app.shell.toggle_ai_panel();
                    app.status = if app.shell.ai_panel_open {
                        "AI panel opened.".to_string()
                    } else {
                        "AI panel hidden.".to_string()
                    };
                    continue;
                }
                if matches!(key.code, KeyCode::F(3)) {
                    if app.shell.enter_ai() {
                        app.status = "AI focus entered.".to_string();
                    } else {
                        app.status = "Open the AI panel first.".to_string();
                    }
                    continue;
                }
                if app.search_active {
                    match key.code {
                        KeyCode::Esc => {
                            end_search(&mut app);
                        }
                        KeyCode::Enter => {
                            if let Some(selected) =
                                app.search_results.get(app.search_selected).cloned()
                            {
                                app.installer.package_name_input = selected.name;
                                end_search(&mut app);
                                app.mode = UiMode::PackagePrompt;
                                app.input_mode = InputMode::Nav;
                            }
                        }
                        KeyCode::Backspace => {
                            app.search_query.pop();
                            app.refresh_search_results();
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            if app.search_selected > 0 {
                                app.search_selected -= 1;
                            }
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            if app.search_selected + 1 < app.search_results.len() {
                                app.search_selected += 1;
                            }
                        }
                        KeyCode::Char(c) => {
                            if !c.is_control() {
                                app.search_query.push(c);
                                app.refresh_search_results();
                            }
                        }
                        _ => {}
                    }
                    continue;
                }
                if app.shell.focus == ShellFocus::Hub {
                    match key.code {
                        KeyCode::Up | KeyCode::Char('k') => {
                            app.shell.select_prev_module();
                            preview_selected_module(&mut app);
                            app.status =
                                format!("Hub selection: {}", app.shell.selected_module.label());
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            app.shell.select_next_module();
                            preview_selected_module(&mut app);
                            app.status =
                                format!("Hub selection: {}", app.shell.selected_module.label());
                        }
                        KeyCode::Right | KeyCode::Char('l') => {
                            let result = enter_selected_module(&mut app);
                            if matches!(result, ModuleEntryResult::ExitRequested) {
                                app.exit_return_mode = app.mode;
                                app.mode = UiMode::ExitConfirm;
                                app.status =
                                    "Exit selected. Confirm to close AIOS Hub.".to_string();
                            } else {
                                app.status = result.status_message();
                            }
                        }
                        KeyCode::Enter => {
                            let result = enter_selected_module(&mut app);
                            if matches!(result, ModuleEntryResult::ExitRequested) {
                                app.exit_return_mode = app.mode;
                                app.mode = UiMode::ExitConfirm;
                                app.status =
                                    "Exit selected. Confirm to close AIOS Hub.".to_string();
                            } else {
                                app.status = result.status_message();
                            }
                        }
                        _ => {}
                    }
                    if matches!(
                        key.code,
                        KeyCode::Up
                            | KeyCode::Down
                            | KeyCode::Char('k')
                            | KeyCode::Char('j')
                            | KeyCode::Right
                            | KeyCode::Char('l')
                            | KeyCode::Enter
                    ) {
                        continue;
                    }
                }
                if app.shell.focus == ShellFocus::Ai {
                    match key.code {
                        KeyCode::Esc => {
                            app.shell.return_to_hub();
                            app.status = "Returned to Hub focus.".to_string();
                        }
                        KeyCode::Enter => {
                            app.status = "AI panel is a placeholder for now.".to_string();
                        }
                        _ => {}
                    }
                    continue;
                }
                if matches!(key.code, KeyCode::Esc | KeyCode::Left)
                    && app.shell.focus == ShellFocus::Tool
                    && can_return_to_hub_focus(&app)
                    && !(app.shell.active_module == HubModule::Installer
                        && matches!(key.code, KeyCode::Left))
                {
                    app.shell.return_to_hub();
                    app.status = "Returned to Hub focus.".to_string();
                    continue;
                }
                if app.shell.focus == ShellFocus::Tool
                    && app.shell.active_module == HubModule::UsbTool
                {
                    if let Some(status) = app.usb.handle_key(key.code) {
                        app.status = status;
                    }
                    continue;
                }
                if app.shell.focus == ShellFocus::Tool
                    && app.shell.active_module == HubModule::Settings
                {
                    if let Some(status) = app.settings.handle_key(key.code) {
                        app.status = status;
                    }
                    continue;
                }
                if app.shell.focus == ShellFocus::Tool && app.shell.active_module == HubModule::Aisa
                {
                    if let Some(status) = app.aisa.handle_key_event(key) {
                        app.status = status;
                    }
                    continue;
                }
                if app.shell.focus == ShellFocus::Tool
                    && app.shell.active_module == HubModule::Shortcuts
                {
                    if let Some(status) = app.shortcuts.handle_key(key.code) {
                        app.status = status;
                    }
                    continue;
                }
                if app.shell.focus == ShellFocus::Tool
                    && app.shell.active_module == HubModule::WayfireSettings
                {
                    if let Some(status) = app.wayfire_settings.handle_key(key.code) {
                        app.status = status;
                    }
                    continue;
                }
                if app.shell.focus == ShellFocus::Tool
                    && app.shell.active_module == HubModule::Installer
                    && matches!(
                        key.code,
                        KeyCode::Left | KeyCode::Right | KeyCode::Char('h') | KeyCode::Char('l')
                    )
                {
                    if handle_tab_switch(&mut app, key.code) {
                        continue;
                    }
                }
                match app.mode {
                    UiMode::PackagePrompt => match key.code {
                        KeyCode::Esc => {
                            if app.input_mode == InputMode::Insert {
                                app.input_mode = InputMode::Nav;
                            } else {
                                app.shell.return_to_hub();
                                app.status = "Returned to Hub focus.".to_string();
                            }
                        }
                        KeyCode::Char('/') => {
                            start_search(&mut app);
                        }
                        KeyCode::Char('o') if app.input_mode == InputMode::Nav => {
                            app.open_file_picker();
                        }
                        _ if is_list_shortcut(&key) => {
                            switch_to_apps_tab(&mut app);
                        }
                        KeyCode::Enter => {
                            app.prepare_from_package_name();
                        }
                        KeyCode::Backspace => {
                            if app.input_mode == InputMode::Insert {
                                app.installer.package_name_input.pop();
                            }
                        }
                        KeyCode::Char(c) => {
                            if app.input_mode == InputMode::Nav && c == 'i' {
                                app.input_mode = InputMode::Insert;
                            } else if app.input_mode == InputMode::Insert && !c.is_control() {
                                app.installer.package_name_input.push(c);
                            }
                        }
                        _ => {}
                    },

                    UiMode::Info => match key.code {
                        KeyCode::Char('q') => {
                            append_debug_log("[exit-break] reason=InfoQ");
                            break;
                        }
                        KeyCode::Char('o') => {
                            app.open_file_picker();
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            scroll_output(&mut app, -1);
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            scroll_output(&mut app, 1);
                        }
                        KeyCode::PageUp => {
                            scroll_output(&mut app, -10);
                        }
                        KeyCode::PageDown => {
                            scroll_output(&mut app, 10);
                        }
                        KeyCode::Char('/') => {
                            start_search(&mut app);
                        }
                        KeyCode::Enter | KeyCode::Char('i') => app.begin_sudo_prompt(),
                        KeyCode::Esc => {
                            if matches!(app.backend, Backend::AptName) {
                                app.mode = UiMode::PackagePrompt;
                                app.status = "Enter a package name and press Enter to simulate install, or 'q' to quit.".to_string();
                            }
                        }
                        _ if is_list_shortcut(&key) => {
                            switch_to_apps_tab(&mut app);
                        }
                        _ => {}
                    },

                    UiMode::Done => {
                        if let Some(source) = app.repos.pending_review.clone() {
                            match key.code {
                                KeyCode::Char('y') => {
                                    app.repos.pending_review = None;
                                    app.repos.focus_source = Some(source);
                                    switch_to_repos_tab(&mut app);
                                }
                                KeyCode::Char('n') | KeyCode::Esc => {
                                    app.repos.pending_review = None;
                                }
                                _ => {}
                            }
                            continue;
                        }
                        match key.code {
                            KeyCode::Char('q') => {
                                append_debug_log("[exit-break] reason=DoneQ");
                                break;
                            }
                            KeyCode::Char('o') => {
                                if app.shell.current_tab == TopTab::Install {
                                    app.open_file_picker();
                                }
                            }
                            KeyCode::Up | KeyCode::Char('k') => {
                                scroll_output(&mut app, -1);
                            }
                            KeyCode::Down | KeyCode::Char('j') => {
                                scroll_output(&mut app, 1);
                            }
                            KeyCode::PageUp => {
                                scroll_output(&mut app, -10);
                            }
                            KeyCode::PageDown => {
                                scroll_output(&mut app, 10);
                            }
                            KeyCode::Char('/') => {
                                start_search(&mut app);
                            }
                            KeyCode::Enter => {
                                append_debug_log(&format!(
                                "[done-enter] mode={:?} tab={:?} last_success={:?} post_install_success={} backend={:?} file_mode={}",
                                app.mode,
                                app.shell.current_tab,
                                app.last_success,
                                app.post_install_success,
                                app.backend,
                                app.file.is_some()
                            ));
                                app.push_logs(&format!(
                                "[debug] done enter: mode={:?} tab={:?} last_success={:?} post_install_success={} backend={:?} file_mode={}\n",
                                app.mode,
                                app.shell.current_tab,
                                app.last_success,
                                app.post_install_success,
                                app.backend,
                                app.file.is_some()
                            ));
                                if let Some(tab) = app.shell.done_return_tab.take() {
                                    match tab {
                                        TopTab::Install => switch_to_install_tab(&mut app),
                                        TopTab::Apps => switch_to_apps_tab(&mut app),
                                        TopTab::Repos => switch_to_repos_tab(&mut app),
                                        TopTab::Updates => switch_to_updates_tab(&mut app),
                                        TopTab::Ppas => switch_to_ppas_tab(&mut app),
                                    }
                                } else if app.post_install_success {
                                    switch_to_apps_tab(&mut app);
                                    app.post_install_success = false;
                                } else if app.last_success == Some(false) {
                                    reset_after_done(&mut app);
                                } else {
                                    switch_to_apps_tab(&mut app);
                                }
                            }
                            _ if is_list_shortcut(&key) => {
                                switch_to_apps_tab(&mut app);
                            }
                            _ => {}
                        }
                    }

                    UiMode::SudoPrompt => match key.code {
                        KeyCode::Esc => {
                            if app.sudo_action == crate::app::SudoAction::Uninstall {
                                app.mode = UiMode::InstalledList;
                                app.apps.pending_uninstall = None;
                                app.status =
                                    "Uninstall cancelled. Press Esc or 'q' to return.".to_string();
                            } else if matches!(
                                app.sudo_action,
                                crate::app::SudoAction::RepoAdd
                                    | crate::app::SudoAction::RepoRemove
                            ) {
                                app.mode = UiMode::ReposList;
                                app.status = "Repo action cancelled.".to_string();
                            } else if matches!(
                                app.sudo_action,
                                crate::app::SudoAction::UpdateCheck
                                    | crate::app::SudoAction::UpdateAll
                                    | crate::app::SudoAction::UpdateOne
                            ) {
                                app.mode = UiMode::Updates;
                                app.status = "Update action cancelled.".to_string();
                                app.updates.quiet = false;
                                app.updates.quiet_log.clear();
                                app.updates.refresh_pending = false;
                            } else {
                                app.mode = UiMode::Info;
                                app.status =
                                    "Press Enter or 'i' to install, 'q' to quit.".to_string();
                            }
                            app.sudo_buffer.clear();
                            app.sudo_error = None;
                        }
                        KeyCode::Enter => app.run_sudo_action(),
                        KeyCode::Backspace => {
                            app.sudo_buffer.pop();
                        }
                        KeyCode::Char(c) => {
                            if !c.is_control() {
                                app.sudo_buffer.push(c);
                            }
                        }
                        _ => {}
                    },

                    UiMode::InstalledList => match key.code {
                        KeyCode::Esc | KeyCode::Char('q') => {
                            switch_to_install_tab(&mut app);
                        }
                        KeyCode::PageUp => {
                            scroll_output(&mut app, -10);
                        }
                        KeyCode::PageDown => {
                            scroll_output(&mut app, 10);
                        }
                        KeyCode::Char('t') => {
                            ensure_managed_apps_cache(&mut app);
                            if !app.apps.system_cache_valid {
                                let (existing_paths, existing_packages) =
                                    managed_app_identity_sets(&app.apps.managed_cache);
                                let (apps_found, _stats) =
                                    discover_system_apps(&existing_paths, &existing_packages);
                                app.apps.system_cache = apps_found;
                                app.apps.system_cache_valid = true;
                            }
                            let items = build_current_installed_list_items(&app);
                            if let Some(selected) = items.get(app.apps.list_index) {
                                match selected {
                                    InstalledListItem::ManagedApp(app_item) => {
                                        app.toggle_launcher_for_app(app_item);
                                        app.apps.managed_cache_valid = false;
                                    }
                                    InstalledListItem::SystemApp(_)
                                    | InstalledListItem::Section(_) => {
                                        app.status = "AIOS: Launcher toggle not available for package-provided launchers"
                                            .to_string();
                                        app.push_logs(
                                            "AIOS: Launcher toggle not available for package-provided launchers\n",
                                        );
                                    }
                                }
                            }
                        }
                        KeyCode::Char('d') => {
                            ensure_managed_apps_cache(&mut app);
                            if !app.apps.system_cache_valid {
                                let (existing_paths, existing_packages) =
                                    managed_app_identity_sets(&app.apps.managed_cache);
                                let (apps_found, _stats) =
                                    discover_system_apps(&existing_paths, &existing_packages);
                                app.apps.system_cache = apps_found;
                                app.apps.system_cache_valid = true;
                            }
                            let items = build_current_installed_list_items(&app);
                            if let Some(selected) = items.get(app.apps.list_index) {
                                match selected {
                                    InstalledListItem::ManagedApp(app_item) => {
                                        let is_supported = matches!(
                                            app_item.meta,
                                            crate::model::installed_app::BackendMeta::Apt { .. }
                                                | crate::model::installed_app::BackendMeta::Deb { .. }
                                        );
                                        if is_supported {
                                            app.apps.pending_uninstall = Some(app_item.clone());
                                            app.uninstall_choice_index = 0;
                                            app.uninstall_mode =
                                                crate::model::installed_app::UninstallMode::Remove;
                                            app.mode = UiMode::UninstallChoice;
                                        } else {
                                            app.status =
                                                "Uninstall only supported for apt/.deb apps."
                                                    .to_string();
                                        }
                                    }
                                    InstalledListItem::SystemApp(_)
                                    | InstalledListItem::Section(_) => {
                                        app.status =
                                            "Uninstall only supported for AIOS-managed apps."
                                                .to_string();
                                    }
                                }
                            }
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            if app.apps.list_index > 0 {
                                app.apps.list_index -= 1;
                            }
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            if app.apps.list_len > 0 && app.apps.list_index + 1 < app.apps.list_len
                            {
                                app.apps.list_index += 1;
                            }
                        }
                        _ => {}
                    },

                    UiMode::InstalledListLoading => match key.code {
                        KeyCode::Esc | KeyCode::Char('q') => {
                            app.apps.system_loading_primed = false;
                            switch_to_install_tab(&mut app);
                        }
                        _ => {}
                    },

                    UiMode::ReposOverview => match key.code {
                        KeyCode::Esc | KeyCode::Char('q') => {
                            switch_to_install_tab(&mut app);
                        }
                        _ => {}
                    },

                    UiMode::ReposList => match key.code {
                        KeyCode::Esc | KeyCode::Char('q') => {
                            switch_to_install_tab(&mut app);
                        }
                        KeyCode::Char('a') => {
                            app.repos.input.clear();
                            app.repos.error = None;
                            app.mode = UiMode::ReposAddPrompt;
                        }
                        KeyCode::Char('r') => {
                            ensure_repos_cache(&mut app);
                            if let Some(entry) = app.repos.list_items.get(app.repos.list_index) {
                                if !entry.is_system
                                    && !entry.source_value.starts_with("AIOS-managed PPAs")
                                {
                                    app.repos.pending_remove = Some(entry.source_value.clone());
                                    app.repos.pending_remove_impact =
                                        Some(build_repo_remove_impact(&entry.source_value));
                                    app.mode = UiMode::ReposRemoveConfirm;
                                } else {
                                    app.status = "System PPAs are read-only in AIOS.".to_string();
                                }
                            }
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            if app.repos.list_index > 0 {
                                app.repos.list_index -= 1;
                            }
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            ensure_repos_cache(&mut app);
                            let total = app.repos.list_items.len();
                            if total > 0 && app.repos.list_index + 1 < total {
                                app.repos.list_index += 1;
                            }
                        }
                        _ => {}
                    },

                    UiMode::Updates => match key.code {
                        KeyCode::Esc | KeyCode::Char('q') => {
                            switch_to_install_tab(&mut app);
                        }
                        KeyCode::Enter | KeyCode::Char('r') => {
                            append_debug_log(&format!(
                                "[updates-refresh-key] mode={:?} in_progress={}",
                                app.mode, app.updates.in_progress
                            ));
                            app.updates.quiet = true;
                            app.updates.quiet_log.clear();
                            app.updates.last_error = None;
                            app.sudo_action = crate::app::SudoAction::UpdateCheck;
                            app.mode = UiMode::SudoPrompt;
                            app.status =
                                "AIOS needs your password to check for updates.".to_string();
                            app.sudo_buffer.clear();
                            app.sudo_error = None;
                            append_debug_log(&format!(
                                "[updates-sudo-open] action={:?} mode={:?}",
                                app.sudo_action, app.mode
                            ));
                        }
                        KeyCode::PageUp => {
                            scroll_output(&mut app, -10);
                        }
                        KeyCode::PageDown => {
                            scroll_output(&mut app, 10);
                        }
                        KeyCode::Char('u') => {
                            if app.updates.in_progress {
                                app.status = "Update check in progress.".to_string();
                            } else if app.updates.checked {
                                app.mode = UiMode::UpdatesList;
                                app.updates.list_index = 0;
                                app.updates.list_scroll = 0;
                            } else {
                                app.status = "Check updates first.".to_string();
                            }
                        }
                        _ => {}
                    },

                    UiMode::UpdatesList => match key.code {
                        KeyCode::Esc | KeyCode::Char('q') => {
                            app.mode = UiMode::Updates;
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            if app.updates.list_index > 0 {
                                app.updates.list_index -= 1;
                            }
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            let total = 1 + app.updates.packages.len();
                            if total > 0 && app.updates.list_index + 1 < total {
                                app.updates.list_index += 1;
                            }
                        }
                        KeyCode::Enter => {
                            if app.updates.list_index == 0 {
                                app.mode = UiMode::UpdatesConfirmAll;
                            } else if let Some(pkg) =
                                app.updates.packages.get(app.updates.list_index - 1)
                            {
                                app.updates.quiet = false;
                                app.updates.action = Some(UpdateAction::UpgradeOne(pkg.clone()));
                                app.sudo_action = crate::app::SudoAction::UpdateOne;
                                app.mode = UiMode::SudoPrompt;
                                app.status =
                                    format!("AIOS needs your password to update '{}'.", pkg);
                                app.sudo_buffer.clear();
                                app.sudo_error = None;
                            }
                        }
                        KeyCode::Char('u') => {
                            // no-op (Enter handles update action)
                        }
                        _ => {}
                    },

                    UiMode::UpdatesConfirmAll => match key.code {
                        KeyCode::Char('y') => {
                            app.updates.quiet = false;
                            app.sudo_action = crate::app::SudoAction::UpdateAll;
                            app.mode = UiMode::SudoPrompt;
                            app.status = "AIOS needs your password to update packages.".to_string();
                            app.sudo_buffer.clear();
                            app.sudo_error = None;
                        }
                        KeyCode::Char('n') | KeyCode::Esc => {
                            app.mode = UiMode::UpdatesList;
                        }
                        _ => {}
                    },

                    UiMode::ReposAddPrompt => match key.code {
                        KeyCode::Esc => {
                            app.mode = UiMode::ReposList;
                        }
                        KeyCode::Enter => {
                            let value = app.repos.input.trim();
                            if !value.starts_with("ppa:") || !value.contains('/') {
                                app.repos.error =
                                    Some("Expected format: ppa:owner/name".to_string());
                                return Ok(());
                            }
                            app.repos.error = None;
                            app.sudo_action = crate::app::SudoAction::RepoAdd;
                            app.mode = UiMode::SudoPrompt;
                            app.status =
                                "AIOS needs your password to add this repository.".to_string();
                            app.sudo_buffer.clear();
                            app.sudo_error = None;
                        }
                        KeyCode::Backspace => {
                            app.repos.input.pop();
                        }
                        KeyCode::Char(c) => {
                            if !c.is_control() {
                                app.repos.input.push(c);
                            }
                        }
                        _ => {}
                    },

                    UiMode::ReposRemoveConfirm => match key.code {
                        KeyCode::Char('y') => {
                            if app.repos.pending_remove.is_some() {
                                app.sudo_action = crate::app::SudoAction::RepoRemove;
                                app.mode = UiMode::SudoPrompt;
                                app.status = "AIOS needs your password to remove this repository."
                                    .to_string();
                                app.sudo_buffer.clear();
                                app.sudo_error = None;
                            }
                        }
                        KeyCode::Char('n') | KeyCode::Esc => {
                            app.repos.pending_remove = None;
                            app.repos.pending_remove_impact = None;
                            app.mode = UiMode::ReposList;
                        }
                        _ => {}
                    },

                    UiMode::ExitConfirm => match key.code {
                        KeyCode::Enter | KeyCode::Char('y') => {
                            append_debug_log("[exit-break] reason=ExitConfirm");
                            break;
                        }
                        KeyCode::Esc | KeyCode::Char('n') => {
                            app.mode = app.exit_return_mode;
                            app.shell.return_to_hub();
                            app.status = "Exit cancelled.".to_string();
                        }
                        _ => {}
                    },

                    UiMode::UninstallChoice => match key.code {
                        KeyCode::Up | KeyCode::Char('k') => {
                            if app.uninstall_choice_index > 0 {
                                app.uninstall_choice_index -= 1;
                            }
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            if app.uninstall_choice_index < 2 {
                                app.uninstall_choice_index += 1;
                            }
                        }
                        KeyCode::Enter => {
                            match app.uninstall_choice_index {
                                0 => {
                                    app.uninstall_mode =
                                        crate::model::installed_app::UninstallMode::Remove;
                                }
                                1 => {
                                    app.uninstall_mode =
                                        crate::model::installed_app::UninstallMode::Purge;
                                }
                                _ => {
                                    app.apps.pending_uninstall = None;
                                    app.mode = UiMode::InstalledList;
                                    continue;
                                }
                            }
                            app.mode = UiMode::SudoPrompt;
                            app.sudo_buffer.clear();
                            app.sudo_error = None;
                            app.sudo_action = crate::app::SudoAction::Uninstall;
                        }
                        KeyCode::Esc => {
                            app.apps.pending_uninstall = None;
                            app.mode = UiMode::InstalledList;
                        }
                        _ => {}
                    },

                    UiMode::LauncherPrompt => match key.code {
                        KeyCode::Char('y') => {
                            app.resolve_launcher_prompt(true);
                        }
                        KeyCode::Char('n') | KeyCode::Esc => {
                            app.resolve_launcher_prompt(false);
                        }
                        _ => {}
                    },

                    UiMode::FilePicker => match key.code {
                        KeyCode::Esc => {
                            app.mode = app.file_picker_return_mode;
                        }
                        KeyCode::Up | KeyCode::Char('k') => {
                            if app.file_picker_index > 0 {
                                app.file_picker_index -= 1;
                            }
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            if app.file_picker_index + 1 < app.file_picker_entries.len() {
                                app.file_picker_index += 1;
                            }
                        }
                        KeyCode::Enter => {
                            let selected =
                                app.file_picker_entries.get(app.file_picker_index).cloned();
                            if let Some(entry) = selected {
                                if entry.is_dir {
                                    app.file_picker_dir = entry.path;
                                    app.refresh_file_picker();
                                } else {
                                    if crate::app::is_supported_file(&entry.path) {
                                        app = App::new(Some(entry.path));
                                    } else {
                                        app.file_picker_error =
                                            Some("Unsupported file type".to_string());
                                    }
                                }
                            }
                        }
                        _ => {}
                    },

                    UiMode::Installing => {
                        // ignore keys while installing
                    }
                    UiMode::Updating => {
                        // ignore keys while updating
                    }
                }
            }
        }
    }

    append_debug_log("[run-app-end]");
    Ok(())
}

fn discover_system_ppas() -> Vec<String> {
    let managed: std::collections::HashSet<String> = {
        let db = PpaDb::load();
        db.ppas.into_iter().map(|p| p.source_value).collect()
    };
    let mut result: Vec<String> = Vec::new();
    let mut sources = Vec::new();
    sources.push(PathBuf::from("/etc/apt/sources.list"));
    let list_dir = PathBuf::from("/etc/apt/sources.list.d");
    if let Ok(entries) = fs::read_dir(list_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("list") | Some("sources")
            ) {
                sources.push(path);
            }
        }
    }

    for path in sources {
        let Ok(data) = fs::read_to_string(&path) else {
            continue;
        };
        let is_sources = path.extension().and_then(|s| s.to_str()) == Some("sources");
        for line in data.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if is_sources {
                if let Some(rest) = line.strip_prefix("URIs:") {
                    for uri in rest.split_whitespace() {
                        if uri.contains("ppa.launchpad.net")
                            || uri.contains("ppa.launchpadcontent.net")
                        {
                            let normalized = normalize_ppa_identifier(uri);
                            if let Some(id) = normalized {
                                if managed.contains(&id) {
                                    continue;
                                }
                            }
                            result.push(format!("URIs: {}", uri));
                        }
                    }
                }
                continue;
            } else if !line.starts_with("deb ") && !line.starts_with("deb-src ") {
                continue;
            }
            if line.contains("ppa.launchpad.net") || line.contains("ppa.launchpadcontent.net") {
                let normalized = line
                    .split_whitespace()
                    .find_map(|token| normalize_ppa_identifier(token));
                if let Some(id) = normalized {
                    if managed.contains(&id) {
                        continue;
                    }
                }
                result.push(line.to_string());
            }
        }
    }

    result.sort();
    result.dedup();
    result
}

fn refresh_managed_apps_cache(app: &mut App) {
    let mut apps = InstalledDb::load().apps;
    apps.sort_by_key(|a| {
        let key = if a.display_name.is_empty() {
            a.app_id.clone()
        } else {
            a.display_name.clone()
        };
        key.to_lowercase()
    });
    app.apps.managed_cache = apps;
    app.apps.managed_cache_valid = true;
}

fn ensure_managed_apps_cache(app: &mut App) {
    if !app.apps.managed_cache_valid {
        refresh_managed_apps_cache(app);
    }
}

fn managed_app_identity_sets(
    apps: &[crate::model::installed_app::InstalledApp],
) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut existing_paths = BTreeSet::new();
    let mut existing_packages = BTreeSet::new();
    for app_item in apps.iter() {
        if let Some(path) = &app_item.launcher_path {
            existing_paths.insert(path.clone());
        }
        existing_packages.insert(app_item.app_id.clone());
    }
    (existing_paths, existing_packages)
}

fn build_current_installed_list_items(app: &App) -> Vec<InstalledListItem> {
    build_installed_list_items(&app.apps.managed_cache, &app.apps.system_cache)
}

fn refresh_repos_cache(app: &mut App) {
    let mut db = PpaDb::load();
    db.ppas.sort_by_key(|p| p.source_value.to_lowercase());
    let installed = InstalledDb::load();
    let system_ppas = discover_system_ppas();
    let mut items: Vec<RepoListItem> = Vec::new();
    items.push(RepoListItem {
        source_value: format!("AIOS-managed PPAs ({})", db.ppas.len()),
        enabled: true,
        is_system: true,
        installed_count: None,
    });
    if db.ppas.is_empty() {
        items.push(RepoListItem {
            source_value: "No PPAs added by AIOS.".to_string(),
            enabled: false,
            is_system: true,
            installed_count: None,
        });
    } else {
        for entry in &db.ppas {
            let installed_count = db
                .provenance
                .iter()
                .filter(|p| p.source_value == entry.source_value)
                .filter(|p| installed.apps.iter().any(|a| a.app_id == p.package_name))
                .count();
            items.push(RepoListItem {
                source_value: entry.source_value.clone(),
                enabled: entry.enabled,
                is_system: false,
                installed_count: Some(installed_count),
            });
        }
    }
    items.push(RepoListItem {
        source_value: format!("System PPAs (detected) ({})", system_ppas.len()),
        enabled: true,
        is_system: true,
        installed_count: None,
    });
    if system_ppas.is_empty() {
        items.push(RepoListItem {
            source_value: "None detected.".to_string(),
            enabled: false,
            is_system: true,
            installed_count: None,
        });
    } else {
        for entry in system_ppas {
            items.push(RepoListItem {
                source_value: entry,
                enabled: true,
                is_system: true,
                installed_count: None,
            });
        }
    }
    app.repos.list_items = items;
    app.repos.list_cache_valid = true;
}

fn ensure_repos_cache(app: &mut App) {
    if !app.repos.list_cache_valid {
        refresh_repos_cache(app);
    }
}

fn build_repo_remove_impact(source: &str) -> RepoRemoveImpact {
    let db = PpaDb::load();
    let provenance_names = installed_provenance_for_source(&db, source);
    let (repairable, risky, unknown) = classify_rewind_readiness(&provenance_names);
    RepoRemoveImpact {
        provenance_names,
        repairable,
        risky,
        unknown,
    }
}

fn normalize_ppa_identifier(input: &str) -> Option<String> {
    let host = if let Some(pos) = input.find("ppa.launchpadcontent.net/") {
        Some((pos, "ppa.launchpadcontent.net/"))
    } else if let Some(pos) = input.find("ppa.launchpad.net/") {
        Some((pos, "ppa.launchpad.net/"))
    } else {
        None
    }?;
    let path_start = host.0 + host.1.len();
    let path = &input[path_start..];
    let mut parts = path.split('/').filter(|p| !p.is_empty());
    let owner = parts.next()?;
    let name = parts.next()?;
    Some(format!("ppa:{owner}/{name}"))
}

fn installed_provenance_for_source(db: &PpaDb, source_value: &str) -> Vec<String> {
    let installed = InstalledDb::load();
    let mut names: Vec<String> = db
        .provenance
        .iter()
        .filter(|p| p.source_value == source_value)
        .filter(|p| installed.apps.iter().any(|a| a.app_id == p.package_name))
        .map(|p| p.package_name.clone())
        .collect();
    names.sort();
    names.dedup();
    names
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RewindReadiness {
    Repairable,
    Risky,
    Unknown,
}

fn classify_rewind_readiness(pkgs: &[String]) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut repairable = Vec::new();
    let mut risky = Vec::new();
    let mut unknown = Vec::new();
    for pkg in pkgs {
        match classify_package_rewindability(pkg) {
            RewindReadiness::Repairable => repairable.push(pkg.clone()),
            RewindReadiness::Risky => risky.push(pkg.clone()),
            RewindReadiness::Unknown => unknown.push(pkg.clone()),
        }
    }
    (repairable, risky, unknown)
}

fn classify_package_rewindability(pkg: &str) -> RewindReadiness {
    let output = Command::new("apt-cache").args(["policy", pkg]).output();
    let Ok(output) = output else {
        return RewindReadiness::Unknown;
    };
    if !output.status.success() {
        return RewindReadiness::Unknown;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut saw_ppa = false;
    let mut saw_non_ppa = false;
    let mut in_versions = false;
    for line in stdout.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("Version table:") {
            in_versions = true;
            continue;
        }
        if !in_versions {
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("***")
            || trimmed.chars().next().map(|c| c.is_ascii_digit()) == Some(true)
        {
            continue;
        }
        if !line.starts_with(' ') && !line.starts_with('\t') {
            break;
        }
        for token in trimmed.split_whitespace() {
            if token.contains("ppa.launchpad.net") || token.contains("ppa.launchpadcontent.net") {
                saw_ppa = true;
            } else if token.starts_with("http://") || token.starts_with("https://") {
                saw_non_ppa = true;
            }
        }
    }
    if saw_non_ppa {
        RewindReadiness::Repairable
    } else if saw_ppa {
        RewindReadiness::Risky
    } else {
        RewindReadiness::Unknown
    }
}

fn push_rewind_samples(label: &str, items: &[String], lines: &mut Vec<Line>) {
    if items.is_empty() {
        return;
    }
    let max_show = 4usize;
    let mut shown = items.to_vec();
    shown.sort();
    if shown.len() > max_show {
        shown.truncate(max_show);
    }
    lines.push(Line::from(format!("{label}: {}", shown.join(", "))));
    if items.len() > shown.len() {
        lines.push(Line::from(format!(
            "{label}: ...and {} more",
            items.len() - shown.len()
        )));
    }
}

fn build_installed_list_items(
    apps: &[crate::model::installed_app::InstalledApp],
    system_apps: &[DiscoveredApp],
) -> Vec<InstalledListItem> {
    let mut items: Vec<InstalledListItem> = Vec::new();
    items.push(InstalledListItem::Section(format!(
        "Installed Apps ({})",
        apps.len()
    )));
    if apps.is_empty() {
        items.push(InstalledListItem::Section(
            "No installed apps recorded.".to_string(),
        ));
    } else {
        for app_item in apps.iter() {
            items.push(InstalledListItem::ManagedApp(app_item.clone()));
        }
    }
    items.push(InstalledListItem::Section(format!(
        "System Apps (detected) ({})",
        system_apps.len()
    )));
    if system_apps.is_empty() {
        items.push(InstalledListItem::Section("None detected.".to_string()));
    } else {
        for app_item in system_apps.iter() {
            items.push(InstalledListItem::SystemApp(app_item.clone()));
        }
    }
    items
}

fn reset_after_done(app: &mut App) {
    append_debug_log(&format!(
        "[reset-after-done] mode={:?} tab={:?} last_success={:?} post_install_success={} backend={:?} file_mode={}",
        app.mode,
        app.shell.current_tab,
        app.last_success,
        app.post_install_success,
        app.backend,
        app.file.is_some()
    ));
    app.clear_logs();
    app.last_success = None;
    app.post_install_success = false;
    app.install_completed = false;
    app.sudo_buffer.clear();
    app.sudo_error = None;

    if matches!(app.backend, Backend::AptName) {
        app.installer.package_name_input.clear();
        app.installer.apt_package_name = None;
        app.installer.install_target.clear();
        app.meta = crate::deb::DebMetadata::default();
        app.installer.will_install.clear();
        app.installer.missing_deps.clear();
        app.installer.safe_to_install = false;
        app.status =
            "Enter a package name and press Enter to simulate install, or 'q' to quit.".to_string();
        app.mode = UiMode::PackagePrompt;
        return;
    }

    app.mode = UiMode::Info;
    app.status = match app.backend {
        Backend::Deb => {
            if app.installer.safe_to_install {
                "Ready. Press Enter or 'i' to install, 'q' to quit.".to_string()
            } else {
                "Cannot install safely: dependencies unresolved.".to_string()
            }
        }
        Backend::AppImage => {
            "AppImage ready. Press Enter or 'i' to install, 'q' to quit.".to_string()
        }
        Backend::FlatpakFile => {
            "Flatpak file ready. Press Enter or 'i' to install, 'q' to quit.".to_string()
        }
        Backend::Tarball => {
            "Tarball detected. Press Enter or 'i' to install into your home directory, 'q' to quit."
                .to_string()
        }
        Backend::WineExe => {
            "Windows EXE detected. Press Enter or 'i' to run installer via Wine, 'q' to quit."
                .to_string()
        }
        Backend::AptName => {
            "Enter a package name and press Enter to simulate install, or 'q' to quit.".to_string()
        }
    };
}

fn reset_to_fresh_prompt(app: &mut App) {
    app.clear_logs();
    app.last_success = None;
    app.post_install_success = false;
    app.install_completed = false;
    app.sudo_buffer.clear();
    app.sudo_error = None;
    app.installer.package_name_input.clear();
    app.installer.apt_package_name = None;
    app.installer.install_target.clear();
    app.meta = crate::deb::DebMetadata::default();
    app.installer.will_install.clear();
    app.installer.missing_deps.clear();
    app.installer.safe_to_install = false;
    app.file = None;
    app.backend = Backend::AptName;
    app.status =
        "Enter a package name and press Enter to simulate install, or 'q' to quit.".to_string();
    app.mode = UiMode::PackagePrompt;
}

fn is_list_shortcut(key: &crossterm::event::KeyEvent) -> bool {
    matches!(key.code, KeyCode::F(1) | KeyCode::Tab)
        || (key.code == KeyCode::Char('l') && key.modifiers.contains(KeyModifiers::CONTROL))
}

fn launcher_state_label(app_item: &crate::model::installed_app::InstalledApp) -> String {
    let Some(path) = app_item.launcher_path.as_deref() else {
        return "none".to_string();
    };
    let path_buf = PathBuf::from(path);
    if !is_aios_launcher_path(&path_buf) {
        return "package".to_string();
    }
    if path.ends_with(".desktop.disabled") {
        return "aios-disabled".to_string();
    }
    if !path.ends_with(".desktop") {
        return "none".to_string();
    }
    if !path_buf.exists() {
        return "none".to_string();
    }
    match desktop_entry_nodisplay(&path_buf) {
        Ok(Some(true)) => "aios-disabled".to_string(),
        Ok(Some(false)) | Ok(None) => "aios-enabled".to_string(),
        Err(_) => "none".to_string(),
    }
}

fn trust_label(app_item: &crate::model::installed_app::InstalledApp) -> &'static str {
    match app_item.trust {
        crate::model::installed_app::RecordTrust::Verified => "verified",
        crate::model::installed_app::RecordTrust::Legacy => "legacy",
        crate::model::installed_app::RecordTrust::Unknown => match app_item.source {
            crate::model::install_profile::InstallSource::AptName
            | crate::model::install_profile::InstallSource::DebFile => "unknown",
            _ => "legacy",
        },
    }
}

fn sanitize_field(value: Option<&str>) -> String {
    let Some(v) = value else {
        return "-".to_string();
    };
    let first_line = v.lines().next().unwrap_or("").trim();
    if first_line.is_empty() {
        "-".to_string()
    } else {
        first_line.to_string()
    }
}

fn footer_hint(app: &App) -> &'static str {
    match app.mode {
        UiMode::PackagePrompt => {
            "Keys: Enter = simulate   / = search   o = open file   i = insert   Esc = back   Ctrl+L/F1/Tab = apps   h/l or ←/→ = tabs"
        }
        UiMode::Info => {
            "Keys: ↑↓/PgUp/PgDn = scroll   Enter/i = install   / = search   o = open file   Ctrl+L/F1/Tab = apps   h/l or ←/→ = tabs   Esc = back   q = quit"
        }
        UiMode::Done => {
            "Keys: ↑↓/PgUp/PgDn = scroll   Enter = apps   o = open file   Ctrl+L/F1/Tab = apps   h/l or ←/→ = tabs   q = quit"
        }
        UiMode::InstalledList => {
            "Keys: Up/Down = navigate   d = uninstall   t = toggle launcher   ←/→ = tabs   Esc/q = back"
        }
        UiMode::InstalledListLoading => "Loading installed apps… Esc/q = cancel   ←/→ = tabs",
        UiMode::ReposOverview => "Keys: ←/→ = tabs   Left on Install returns to Hub",
        UiMode::ReposList => "Keys: Up/Down = navigate   a = add   r = remove   ←/→ = tabs   Esc/q = back",
        UiMode::Updates => "Keys: Enter/r = check   u = open update list   ←/→ = tabs   Esc/q = back",
        UiMode::UpdatesList => "Keys: ↑↓ = navigate   Enter = update   Esc/q = close",
        UiMode::UpdatesConfirmAll => "Keys: y = confirm   n/Esc = cancel",
        UiMode::SudoPrompt => "Keys: Enter = confirm   Esc = cancel   Backspace = delete",
        UiMode::Installing => "Installing… please wait.",
        UiMode::Updating => "Updating… please wait.",
        UiMode::UninstallChoice => "Keys: Enter = select   ↑↓ = choose   Esc = cancel",
        UiMode::LauncherPrompt => "Keys: y = create terminal launcher   n/Esc = skip",
        UiMode::FilePicker => "Keys: Enter = open/select   Esc = cancel   Up/Down = navigate",
        UiMode::ReposAddPrompt => "Keys: Enter = confirm   Esc = cancel   Backspace = delete",
        UiMode::ReposRemoveConfirm => "Keys: y = confirm   n/Esc = cancel",
        UiMode::ExitConfirm => "Keys: Enter/y = exit   Esc/n = cancel",
    }
}

fn shell_footer_hint(app: &App) -> &'static str {
    match app.shell.focus {
        ShellFocus::Hub => "Hub focus: ↑↓ = select module   →/Enter = open   ←/Esc = back   F2 = AI panel   F3 = focus AI",
        ShellFocus::Ai => "AI focus: Esc = return to hub   Enter = placeholder action   F2 = hide panel",
        ShellFocus::Tool => {
            if app.shell.active_module == HubModule::UsbTool {
                app.usb.footer_hint()
            } else if app.shell.active_module == HubModule::Settings {
                app.settings.footer_hint()
            } else if app.shell.active_module == HubModule::Aisa {
                app.aisa.footer_hint()
            } else if app.shell.active_module == HubModule::Shortcuts {
                app.shortcuts.footer_hint()
            } else if app.shell.active_module == HubModule::WayfireSettings {
                app.wayfire_settings.footer_hint()
            } else {
                footer_hint(app)
            }
        }
    }
}

fn aisa_runtime_context(app: &App) -> AisaRuntimeContext {
    AisaRuntimeContext {
        current_module: Some(app.shell.active_module.label().to_string()),
        available_modules: HubModule::ALL
            .iter()
            .copied()
            .filter(|module| module.available())
            .map(|module| module.label().to_string())
            .collect(),
        provider_status: app.aisa.provider_status.label(),
        selected_model_mode: app.aisa.model_mode_label().to_string(),
        selected_model_name: app.aisa.model_display_label(),
        provider_type: "local Ollama".to_string(),
        session_duration: None,
    }
}

fn can_return_to_hub_focus(app: &App) -> bool {
    if app.shell.active_module == HubModule::UsbTool {
        return !matches!(app.usb.screen, UsbScreen::Flashing);
    }
    if app.shell.active_module == HubModule::Settings {
        return app.settings.can_leave_module();
    }
    if app.shell.active_module == HubModule::Aisa {
        return app.aisa.can_leave_module();
    }
    if app.shell.active_module == HubModule::Shortcuts {
        return app.shortcuts.can_leave_module();
    }
    if app.shell.active_module == HubModule::WayfireSettings {
        return app.wayfire_settings.can_leave_module();
    }
    if is_modal_mode(app.mode) || matches!(app.mode, UiMode::Installing | UiMode::Updating) {
        return false;
    }
    if matches!(app.mode, UiMode::PackagePrompt) && app.input_mode == InputMode::Insert {
        return false;
    }
    matches!(
        app.mode,
        UiMode::PackagePrompt
            | UiMode::InstalledList
            | UiMode::InstalledListLoading
            | UiMode::ReposOverview
            | UiMode::ReposList
            | UiMode::Updates
            | UiMode::Done
    )
}

fn scroll_output(app: &mut App, delta: i32) {
    if app.output_lines.is_empty() {
        return;
    }
    if delta < 0 {
        app.output_scroll = app.output_scroll.saturating_sub((-delta) as usize);
        app.output_auto_scroll = false;
    } else {
        app.output_scroll = app.output_scroll.saturating_add(delta as usize);
    }
    if app.output_scroll >= app.output_max_scroll {
        app.output_scroll = app.output_max_scroll;
        app.output_auto_scroll = true;
    }
}

fn pad_render_line(line: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let clean = line.replace('\r', "");
    let mut chars: Vec<char> = clean.chars().collect();
    if chars.len() > width {
        chars.truncate(width);
        return chars.into_iter().collect();
    }
    while chars.len() < width {
        chars.push(' ');
    }
    chars.into_iter().collect()
}

fn start_search(app: &mut App) {
    if app.shell.current_tab != TopTab::Install {
        return;
    }
    app.search_active = true;
    app.search_query.clear();
    app.search_results.clear();
    app.search_selected = 0;
    app.search_scroll = 0;
    app.search_last_query = None;
}

fn end_search(app: &mut App) {
    app.search_active = false;
    app.search_query.clear();
    app.search_results.clear();
    app.search_selected = 0;
    app.search_scroll = 0;
    app.search_last_query = None;
}

fn switch_to_apps_tab(app: &mut App) {
    append_debug_log(&format!(
        "[switch-apps] from_mode={:?} tab={:?} last_success={:?} post_install_success={} backend={:?} file_mode={}",
        app.mode,
        app.shell.current_tab,
        app.last_success,
        app.post_install_success,
        app.backend,
        app.file.is_some()
    ));
    app.shell.current_tab = TopTab::Apps;
    app.shell.focus = ShellFocus::Tool;
    app.input_mode = InputMode::Nav;
    app.post_install_success = false;
    app.apps.list_return_mode = app.mode;
    app.apps.list_index = 0;
    app.apps.list_scroll = 0;
    if app.apps.managed_cache_valid && app.apps.system_cache_valid {
        app.apps.system_loading_primed = false;
        app.mode = UiMode::InstalledList;
    } else {
        app.apps.system_loading_primed = true;
        app.mode = UiMode::InstalledListLoading;
    }
}

fn switch_to_repos_tab(app: &mut App) {
    append_debug_log(&format!(
        "[switch-repos] from_mode={:?} tab={:?} last_success={:?} post_install_success={} backend={:?} file_mode={}",
        app.mode,
        app.shell.current_tab,
        app.last_success,
        app.post_install_success,
        app.backend,
        app.file.is_some()
    ));
    app.shell.current_tab = TopTab::Repos;
    app.shell.focus = ShellFocus::Tool;
    app.input_mode = InputMode::Nav;
    app.post_install_success = false;
    app.mode = UiMode::ReposOverview;
    app.status = "Repos tab ready. PPAs live on the PPAs tab.".to_string();
}

fn switch_to_ppas_tab(app: &mut App) {
    append_debug_log(&format!(
        "[switch-ppas] from_mode={:?} tab={:?} last_success={:?} post_install_success={} backend={:?} file_mode={}",
        app.mode,
        app.shell.current_tab,
        app.last_success,
        app.post_install_success,
        app.backend,
        app.file.is_some()
    ));
    app.shell.current_tab = TopTab::Ppas;
    app.shell.focus = ShellFocus::Tool;
    app.input_mode = InputMode::Nav;
    app.post_install_success = false;
    app.repos.pending_remove_impact = None;
    app.mode = UiMode::ReposList;
}

fn switch_to_updates_tab(app: &mut App) {
    append_debug_log(&format!(
        "[switch-updates] from_mode={:?} tab={:?} last_success={:?} post_install_success={} backend={:?} file_mode={}",
        app.mode,
        app.shell.current_tab,
        app.last_success,
        app.post_install_success,
        app.backend,
        app.file.is_some()
    ));
    app.shell.current_tab = TopTab::Updates;
    app.shell.focus = ShellFocus::Tool;
    app.input_mode = InputMode::Nav;
    app.post_install_success = false;
    app.mode = UiMode::Updates;
    app.status = if app.updates.checked {
        "Updates tab ready. Press u to review updates or r to run a fresh check.".to_string()
    } else {
        "Updates tab ready. Press Enter or r to check for updates.".to_string()
    };
}

fn switch_to_install_tab(app: &mut App) {
    append_debug_log(&format!(
        "[switch-install] from_mode={:?} tab={:?} last_success={:?} post_install_success={} backend={:?} file_mode={}",
        app.mode,
        app.shell.current_tab,
        app.last_success,
        app.post_install_success,
        app.backend,
        app.file.is_some()
    ));
    app.shell.current_tab = TopTab::Install;
    app.shell.focus = ShellFocus::Tool;
    app.input_mode = InputMode::Nav;
    app.post_install_success = false;
    if matches!(app.mode, UiMode::Installing | UiMode::SudoPrompt) {
        reset_after_done(app);
        return;
    }
    if matches!(
        app.mode,
        UiMode::InstalledList | UiMode::InstalledListLoading | UiMode::UninstallChoice
    ) {
        if app.install_completed {
            reset_to_fresh_prompt(app);
            return;
        }
        if matches!(app.last_install_mode, UiMode::PackagePrompt | UiMode::Info) {
            app.mode = app.last_install_mode;
        } else {
            reset_after_done(app);
        }
    }
    if matches!(
        app.mode,
        UiMode::ReposList
            | UiMode::ReposOverview
            | UiMode::ReposAddPrompt
            | UiMode::ReposRemoveConfirm
            | UiMode::Updates
            | UiMode::UpdatesList
            | UiMode::UpdatesConfirmAll
    ) {
        app.mode = app.last_install_mode;
    }
}

fn handle_tab_switch(app: &mut App, code: KeyCode) -> bool {
    if matches!(app.mode, UiMode::Installing | UiMode::Updating) || is_modal_mode(app.mode) {
        return false;
    }
    if app.input_mode == InputMode::Insert {
        return false;
    }
    if matches!(code, KeyCode::Left | KeyCode::Char('h'))
        && app.shell.current_tab == TopTab::Install
        && can_return_to_hub_focus(app)
    {
        app.shell.return_to_hub();
        app.status = "Returned to Hub focus.".to_string();
        return true;
    }
    let target = match code {
        KeyCode::Left | KeyCode::Char('h') => app.shell.current_tab.prev(),
        KeyCode::Right | KeyCode::Char('l') => app.shell.current_tab.next(),
        _ => return false,
    };
    if target == app.shell.current_tab {
        return true;
    }
    match target {
        TopTab::Install => switch_to_install_tab(app),
        TopTab::Apps => switch_to_apps_tab(app),
        TopTab::Repos => switch_to_repos_tab(app),
        TopTab::Updates => switch_to_updates_tab(app),
        TopTab::Ppas => switch_to_ppas_tab(app),
    }
    true
}

/// helper to create a centered rectangle with percentage width/height
fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints(
            [
                Constraint::Percentage((100 - percent_y) / 2),
                Constraint::Percentage(percent_y),
                Constraint::Percentage((100 - percent_y) / 2),
            ]
            .as_ref(),
        )
        .split(r);

    let vertical = popup_layout[1];

    let horizontal_layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(
            [
                Constraint::Percentage((100 - percent_x) / 2),
                Constraint::Percentage(percent_x),
                Constraint::Percentage((100 - percent_x) / 2),
            ]
            .as_ref(),
        )
        .split(vertical);

    horizontal_layout[1]
}

pub mod spinner {
    use std::time::{Duration, Instant};

    /// Simple TUI spinner for the "Installing..." view.
    ///
    /// Usage:
    /// - Keep a Spinner in your App state (e.g. `install_spinner`).
    /// - Call `spinner.tick()` regularly from your event loop.
    /// - Render `spinner.frame()` in the Installing UI.
    #[derive(Debug, Clone)]
    pub struct Spinner {
        frames: &'static [&'static str],
        idx: usize,
        last_tick: Instant,
        interval: Duration,
    }

    impl Spinner {
        pub fn new(frames: &'static [&'static str], interval: Duration) -> Self {
            Spinner {
                frames,
                idx: 0,
                last_tick: Instant::now(),
                interval,
            }
        }

        /// Returns the current frame (Unicode braille magic).
        pub fn frame(&self) -> &'static str {
            self.frames[self.idx]
        }

        /// Advance the spinner if enough time has passed.
        ///
        /// Returns true if the frame changed (useful to decide if you need to redraw).
        pub fn tick(&mut self) -> bool {
            let now = Instant::now();
            if now.duration_since(self.last_tick) >= self.interval {
                self.idx = (self.idx + 1) % self.frames.len();
                self.last_tick = now;
                true
            } else {
                false
            }
        }
    }

    impl Default for Spinner {
        fn default() -> Self {
            // Nice braille spinner sequence
            const FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
            Spinner::new(FRAMES, Duration::from_millis(90))
        }
    }
}
