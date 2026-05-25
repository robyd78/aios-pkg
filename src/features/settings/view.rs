use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
    Frame,
};

use crate::{
    features::settings::{
        state::{
            bluetooth_device_label, bluetooth_device_state_summary, power_profile_label,
            BluetoothFocus, BluetoothTab, DisplayDialog, DisplayMode, LanguageRegionDialog,
            LanguageRegionRow, PowerDialog, PowerThresholdField,
        },
        SettingsCategory, SettingsState,
    },
    hub::shell::{
        accent_bold_style, active_item_style, inactive_item_style, info_block, modal_block,
        muted_text_style, selected_item_style, shell_panel_block, shell_panel_block_with_border,
    },
};

pub fn render(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let sections = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(30), Constraint::Percentage(70)])
        .split(area);

    render_categories(frame, sections[0], settings);
    render_detail(frame, sections[1], settings);
}

fn render_categories(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let mut lines = vec![
        Line::from(Span::styled(" Settings", accent_bold_style())),
        Line::from(""),
    ];
    let mut current_section = "";
    for category in SettingsCategory::ALL {
        if category.section() != current_section {
            current_section = category.section();
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                current_section.to_string(),
                muted_text_style(),
            )));
        }

        let label = format!("  {}  ", category.label());
        let line = if settings.selected_category == category {
            Line::from(Span::styled(label, selected_item_style()))
        } else if category.available() {
            Line::from(Span::styled(label, active_item_style()))
        } else {
            Line::from(Span::styled(label, inactive_item_style(false)))
        };
        lines.push(line);
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "About, WiFi, Bluetooth, Display, Power, Clock / Alarms, and Language / Region are available. Evented pages update live where supported.",
        muted_text_style(),
    )));

    let widget = Paragraph::new(lines).block(shell_panel_block_with_border(
        " Categories ",
        ratatui::style::Color::Cyan,
    ));
    frame.render_widget(widget, area);
}

fn render_detail(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    match settings.selected_category {
        SettingsCategory::About => render_about(frame, area, settings),
        SettingsCategory::WiFi => render_wifi(frame, area, settings),
        SettingsCategory::Bluetooth => render_bluetooth(frame, area, settings),
        SettingsCategory::Display => render_display(frame, area, settings),
        SettingsCategory::Power => render_power(frame, area, settings),
        SettingsCategory::ClockAlarms => render_clock_alarms(frame, area, settings),
        SettingsCategory::LanguageRegion => render_language_region(frame, area, settings),
        category => render_placeholder(frame, area, category),
    }
}

fn render_status_panel(frame: &mut Frame<'_>, area: Rect, lines: Vec<Line<'static>>) {
    frame.render_widget(
        Paragraph::new(lines).block(shell_panel_block(" Status ")),
        area,
    );
}

fn render_actions_panel(frame: &mut Frame<'_>, area: Rect, lines: Vec<Line<'static>>) {
    frame.render_widget(
        Paragraph::new(lines).block(shell_panel_block(" Actions ")),
        area,
    );
}

fn render_settings_local_tabs(
    frame: &mut Frame<'_>,
    area: Rect,
    title: &str,
    tabs: &[(&str, bool)],
    focused: bool,
    hint: &str,
) {
    let mut spans = vec![Span::raw(" ")];
    for (index, (label, active)) in tabs.iter().enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(if *active {
            Span::styled(format!(" {label} "), selected_item_style())
        } else {
            Span::styled(format!(" {label} "), active_item_style())
        });
    }
    spans.push(Span::raw("   "));
    spans.push(Span::styled(hint.to_string(), muted_text_style()));

    let block = if focused {
        shell_panel_block_with_border(title, ratatui::style::Color::Cyan)
    } else {
        shell_panel_block(title)
    };
    frame.render_widget(Paragraph::new(Line::from(spans)).block(block), area);
}

fn bluetooth_rows_active(settings: &SettingsState) -> bool {
    settings.bluetooth.focus == BluetoothFocus::Content
}

fn render_section_panel(
    frame: &mut Frame<'_>,
    area: Rect,
    title: &str,
    mut lines: Vec<Line<'static>>,
    note: Option<&str>,
) {
    if let Some(note) = note {
        if !lines.is_empty() {
            lines.push(Line::from(""));
        }
        lines.push(Line::from(Span::styled(
            note.to_string(),
            muted_text_style(),
        )));
    }
    frame.render_widget(Paragraph::new(lines).block(shell_panel_block(title)), area);
}

fn is_narrow_detail(area: Rect) -> bool {
    area.width < 46
}

fn render_about(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(7), Constraint::Min(12)])
        .split(area);

    let hero = vec![
        Line::from(Span::styled(" About This Machine", accent_bold_style())),
        Line::from(""),
        Line::from(settings.about.hostname.clone()),
        Line::from(settings.about.machine_model.clone()),
        Line::from(Span::styled(
            "A fastfetch-style identity page for the current AIOS machine.",
            muted_text_style(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(hero).block(info_block(" Machine Identity ")),
        layout[0],
    );

    let detail_layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(layout[1]);

    let left = vec![
        info_line("CPU", &settings.about.cpu),
        info_line("RAM", &settings.about.ram),
        info_line("Storage", &settings.about.storage),
        info_line("GPU", &settings.about.gpu),
        info_line("Kernel", &settings.about.kernel),
    ];
    frame.render_widget(
        Paragraph::new(left).block(shell_panel_block(" Platform ")),
        detail_layout[0],
    );

    let right = vec![
        info_line("Distro / Session", &settings.about.distro_session),
        info_line("Uptime", &settings.about.uptime),
        info_line("Battery", &settings.about.battery),
        info_line("Network", &settings.about.network),
        Line::from(""),
        Line::from(Span::styled(
            "Read-only for now. Future Settings pages will add deeper control surfaces.",
            muted_text_style(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(right).block(shell_panel_block(" Runtime ")),
        detail_layout[1],
    );
}

fn render_placeholder(frame: &mut Frame<'_>, area: Rect, category: SettingsCategory) {
    let lines = vec![
        Line::from(Span::styled(
            format!("{} is planned.", category.label()),
            accent_bold_style(),
        )),
        Line::from(""),
        Line::from(format!(
            "{} belongs to the {} group.",
            category.label(),
            category.section()
        )),
        Line::from(""),
        Line::from(Span::styled(
            "This page is intentionally scaffolded but not implemented yet.",
            muted_text_style(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines).block(shell_panel_block(" Settings Detail ")),
        area,
    );
}

fn render_clock_alarms(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),
            Constraint::Length(4),
            Constraint::Min(11),
            Constraint::Length(4),
        ])
        .split(area);

    let hero = vec![
        Line::from(Span::styled(" Clock / Alarms", accent_bold_style())),
        Line::from(""),
        Line::from(settings.clock_alarms.current_local_time.clone()),
        Line::from(Span::styled(
            format!(
                "TZ: {}  •  Refreshed: {}",
                settings.clock_alarms.timezone_label(),
                settings.clock_alarms.last_refresh_label()
            ),
            muted_text_style(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(hero).block(info_block(" Local Clock ")),
        layout[0],
    );

    let status_lines = vec![
        Line::from(Span::styled(
            settings.clock_alarms.status.clone(),
            Style::default().add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            "Live clock. Sync context is snapshot-backed.",
            muted_text_style(),
        )),
    ];
    render_status_panel(frame, layout[1], status_lines);

    if is_narrow_detail(layout[2]) {
        let stacked = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(5),
                Constraint::Length(6),
                Constraint::Min(6),
            ])
            .split(layout[2]);

        let clock_lines = vec![
            info_line("Now", &settings.clock_alarms.current_local_time),
            info_line("Ticking", "seconds"),
        ];
        render_section_panel(
            frame,
            stacked[0],
            " Clock ",
            clock_lines,
            Some("Local time updates while active."),
        );

        let sync_lines = vec![
            info_line("TZ", &settings.clock_alarms.timezone_label()),
            info_line("Sync", &settings.clock_alarms.clock_sync_label()),
            info_line("NTP", &settings.clock_alarms.ntp_label()),
        ];
        render_section_panel(
            frame,
            stacked[1],
            " Sync Status ",
            sync_lines,
            Some("Use r to refresh snapshot context."),
        );

        let alarm_lines = vec![
            info_line("Status", "not configured"),
            info_line("Storage", "deferred"),
            info_line("Scheduler", "deferred"),
            info_line("Notify", "deferred"),
        ];
        render_section_panel(
            frame,
            stacked[2],
            " Alarm Status ",
            alarm_lines,
            Some("Alarm controls are still deferred."),
        );
    } else {
        let columns = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
            .split(layout[2]);

        let left = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(5), Constraint::Min(6)])
            .split(columns[0]);

        let clock_lines = vec![
            info_line("Now", &settings.clock_alarms.current_local_time),
            info_line("Ticking", "seconds"),
        ];
        render_section_panel(
            frame,
            left[0],
            " Clock ",
            clock_lines,
            Some("Local time updates while this page is active."),
        );

        let sync_lines = vec![
            info_line("TZ", &settings.clock_alarms.timezone_label()),
            info_line("Clock sync", &settings.clock_alarms.clock_sync_label()),
            info_line("Time sync", &settings.clock_alarms.ntp_label()),
        ];
        render_section_panel(
            frame,
            left[1],
            " Sync Status ",
            sync_lines,
            Some("Use r to refresh snapshot context."),
        );

        let alarm_lines = vec![
            info_line("Status", "not configured"),
            info_line("Storage", "deferred"),
            info_line("Scheduler", "deferred"),
            info_line("Notify", "deferred"),
        ];
        render_section_panel(
            frame,
            columns[1],
            " Alarm Status ",
            alarm_lines,
            Some("Alarm controls are still deferred."),
        );
    }

    let footer = vec![
        Line::from(Span::styled("Clock / Alarms:", selected_item_style())),
        Line::from(Span::styled(
            "r: refresh | Esc: back | alarms: planned",
            muted_text_style(),
        )),
        Line::from(Span::styled(
            "Clock is live. Sync context is snapshot.",
            muted_text_style(),
        )),
    ];
    render_actions_panel(frame, layout[3], footer);
}

fn render_language_region(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),
            Constraint::Length(4),
            Constraint::Min(13),
            Constraint::Length(4),
        ])
        .split(area);

    let hero = vec![
        Line::from(Span::styled(" Language / Region", accent_bold_style())),
        Line::from(""),
        Line::from(format!(
            "Time zone: {}  •  Locale: {}",
            settings.language_region.timezone_label(),
            settings.language_region.locale_label()
        )),
        Line::from(Span::styled(
            format!(
                "Now: {}  •  Refresh: {}",
                option_label(&settings.language_region.state.timedate.local_time),
                settings.language_region.last_refresh_label()
            ),
            muted_text_style(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(hero).block(info_block(" Time and Locale ")),
        layout[0],
    );

    let status_lines = vec![
        Line::from(Span::styled(
            settings.language_region.status.clone(),
            Style::default().add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            "Controls first. Locale and keyboard stay read-only here.",
            muted_text_style(),
        )),
    ];
    render_status_panel(frame, layout[1], status_lines);

    let timezone_selected =
        settings.language_region.selected_row_kind() == LanguageRegionRow::Timezone;
    let time_sync_selected =
        settings.language_region.selected_row_kind() == LanguageRegionRow::TimeSync;
    let locale_selected = settings.language_region.selected_row_kind() == LanguageRegionRow::Locale;
    let keyboard_selected =
        settings.language_region.selected_row_kind() == LanguageRegionRow::Keyboard;

    if is_narrow_detail(layout[2]) {
        let stacked = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(5),
                Constraint::Length(6),
                Constraint::Min(10),
            ])
            .split(layout[2]);

        let control_lines = vec![
            control_value_line(
                timezone_selected,
                "Zone",
                &option_label(&settings.language_region.state.timedate.timezone),
            ),
            control_value_line(
                time_sync_selected,
                "Sync",
                settings.language_region.ntp_status_label(),
            ),
        ];
        render_section_panel(
            frame,
            stacked[0],
            " Primary Controls ",
            control_lines,
            Some("Enter edits zone. t toggles sync."),
        );

        let clock_lines = vec![
            info_line(
                "Now",
                &option_label(&settings.language_region.state.timedate.local_time),
            ),
            info_line(
                "UTC",
                &option_label(&settings.language_region.state.timedate.universal_time),
            ),
            info_line(
                "Sync",
                &option_label(
                    &settings
                        .language_region
                        .state
                        .timedate
                        .system_clock_synchronized,
                ),
            ),
            info_line(
                "RTC TZ",
                &option_label(&settings.language_region.state.timedate.rtc_in_local_tz),
            ),
        ];
        render_section_panel(
            frame,
            stacked[1],
            " Clock Status ",
            clock_lines,
            Some("Clock values are snapshot-backed here."),
        );

        let advanced_lines = vec![
            selectable_info_line(
                locale_selected,
                "LANG",
                &option_label(&settings.language_region.state.locale.lang),
            ),
            info_line(
                "LANGUAGE",
                &option_label(&settings.language_region.state.locale.language),
            ),
            info_line(
                "LC_TIME",
                &option_label(&settings.language_region.state.locale.lc_time),
            ),
            info_line(
                "LC_NUM",
                &option_label(&settings.language_region.state.locale.lc_numeric),
            ),
            info_line(
                "LC_MON",
                &option_label(&settings.language_region.state.locale.lc_monetary),
            ),
            info_line(
                "LC_MEAS",
                &option_label(&settings.language_region.state.locale.lc_measurement),
            ),
            selectable_info_line(
                keyboard_selected,
                "X11",
                &option_label(&settings.language_region.state.keyboard.x11_layout),
            ),
            selectable_info_line(
                keyboard_selected,
                "VC",
                &option_label(&settings.language_region.state.keyboard.vc_keymap),
            ),
        ];
        render_section_panel(
            frame,
            stacked[2],
            " Advanced / Locale ",
            advanced_lines,
            Some("Locale and keyboard details are read-only."),
        );
    } else {
        let columns = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(54), Constraint::Percentage(46)])
            .split(layout[2]);

        let left = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(6), Constraint::Min(7)])
            .split(columns[0]);

        let control_lines = vec![
            control_value_line(
                timezone_selected,
                "Time zone",
                &option_label(&settings.language_region.state.timedate.timezone),
            ),
            control_value_line(
                time_sync_selected,
                "Time sync",
                settings.language_region.ntp_status_label(),
            ),
        ];
        render_section_panel(
            frame,
            left[0],
            " Primary Controls ",
            control_lines,
            Some("Enter edits zone. t toggles sync."),
        );

        let clock_lines = vec![
            info_line(
                "Now",
                &option_label(&settings.language_region.state.timedate.local_time),
            ),
            info_line(
                "UTC",
                &option_label(&settings.language_region.state.timedate.universal_time),
            ),
            info_line(
                "Clock sync",
                &option_label(
                    &settings
                        .language_region
                        .state
                        .timedate
                        .system_clock_synchronized,
                ),
            ),
            info_line(
                "RTC local TZ",
                &option_label(&settings.language_region.state.timedate.rtc_in_local_tz),
            ),
        ];
        render_section_panel(
            frame,
            left[1],
            " Clock Status ",
            clock_lines,
            Some("Clock values are snapshot-backed here."),
        );

        let right = vec![
            selectable_info_line(
                locale_selected,
                "LANG",
                &option_label(&settings.language_region.state.locale.lang),
            ),
            info_line(
                "LANGUAGE",
                &option_label(&settings.language_region.state.locale.language),
            ),
            info_line(
                "LC_TIME",
                &option_label(&settings.language_region.state.locale.lc_time),
            ),
            info_line(
                "LC_NUMERIC",
                &option_label(&settings.language_region.state.locale.lc_numeric),
            ),
            info_line(
                "LC_MONETARY",
                &option_label(&settings.language_region.state.locale.lc_monetary),
            ),
            info_line(
                "LC_MEASUREMENT",
                &option_label(&settings.language_region.state.locale.lc_measurement),
            ),
            selectable_info_line(
                keyboard_selected,
                "X11 layout",
                &option_label(&settings.language_region.state.keyboard.x11_layout),
            ),
            selectable_info_line(
                keyboard_selected,
                "VC keymap",
                &option_label(&settings.language_region.state.keyboard.vc_keymap),
            ),
        ];
        render_section_panel(
            frame,
            columns[1],
            " Advanced / Locale ",
            right,
            Some("Locale and keyboard details are read-only."),
        );
    }

    let source_summary = settings
        .language_region
        .state
        .sources
        .iter()
        .map(|source| {
            format!(
                "{}: {}",
                source.name,
                if source.available {
                    "available"
                } else {
                    "unavailable"
                }
            )
        })
        .collect::<Vec<_>>()
        .join("   ");
    let footer = vec![
        Line::from(Span::styled("Language / Region:", selected_item_style())),
        Line::from(Span::styled(
            format!(
                "{} | Enter: zone | t: sync | r: refresh | Esc: back",
                settings.language_region.selected_row_label()
            ),
            muted_text_style(),
        )),
        Line::from(Span::styled(
            if source_summary.is_empty() {
                "Sources: no system sources reported".to_string()
            } else {
                format!("Sources: {source_summary}")
            },
            muted_text_style(),
        )),
    ];
    render_actions_panel(frame, layout[3], footer);

    render_language_region_overlay(frame, area, settings);
}

fn render_language_region_overlay(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    match settings.language_region.dialog {
        LanguageRegionDialog::TimezonePicker { selected } => {
            render_timezone_picker_overlay(frame, area, settings, selected);
        }
        LanguageRegionDialog::TimezonePasswordPrompt => {
            render_timezone_password_overlay(frame, area, settings);
        }
        LanguageRegionDialog::TimeSyncPasswordPrompt => {
            render_time_sync_password_overlay(frame, area, settings);
        }
        LanguageRegionDialog::None => {}
    }
}

fn render_timezone_picker_overlay(
    frame: &mut Frame<'_>,
    area: Rect,
    settings: &SettingsState,
    selected: usize,
) {
    let popup = centered_rect(68, 62, area);
    let choices = settings.language_region.filtered_timezone_choices();
    let mut lines = vec![
        Line::from(Span::styled(" Timezone Picker", accent_bold_style())),
        Line::from(""),
        Line::from(format!(
            "Filter: {}",
            if settings.language_region.timezone_filter.is_empty() {
                "<type to filter>".to_string()
            } else {
                settings.language_region.timezone_filter.clone()
            }
        )),
        Line::from(""),
    ];

    if let Some(message) = &settings.language_region.timezone_modal_message {
        lines.push(Line::from(Span::styled(
            message.clone(),
            selected_item_style(),
        )));
        lines.push(Line::from(""));
    }

    if choices.is_empty() {
        lines.push(Line::from(Span::styled(
            "No timezones match the current filter.",
            muted_text_style(),
        )));
    } else {
        let visible_limit = 16usize;
        let selected = selected.min(choices.len().saturating_sub(1));
        let half_window = visible_limit / 2;
        let start = selected.saturating_sub(half_window);
        let end = (start + visible_limit).min(choices.len());

        for (visible_index, zone) in choices[start..end].iter().enumerate() {
            let index = start + visible_index;
            let marker = if index == selected { "> " } else { "  " };
            let line = format!("{marker}{zone}");
            lines.push(Line::from(if index == selected {
                Span::styled(line, selected_item_style())
            } else {
                Span::raw(line)
            }));
        }

        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("Showing {}-{} of {}", start + 1, end, choices.len()),
            muted_text_style(),
        )));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Enter applies the selected timezone. Esc cancels.",
        muted_text_style(),
    )));

    let block = Paragraph::new(lines).block(modal_block(" Language / Region "));
    frame.render_widget(Clear, popup);
    frame.render_widget(block, popup);
}

fn render_timezone_password_overlay(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let popup = centered_rect(48, 26, area);
    let target = settings
        .language_region
        .pending_timezone
        .clone()
        .unwrap_or_else(|| "<unknown>".to_string());
    let lines = vec![
        Line::from(Span::styled(" Timezone Change", accent_bold_style())),
        Line::from(""),
        Line::from(format!("Target: {target}")),
        Line::from(""),
        Line::from(Span::styled(
            settings
                .language_region
                .timezone_modal_message
                .clone()
                .unwrap_or_else(|| "Administrator password is required.".to_string()),
            muted_text_style(),
        )),
        Line::from(""),
        Line::from(Span::styled("Password field", selected_item_style())),
        Line::from(format!(
            "[{}]",
            settings.language_region.masked_timezone_password()
        )),
        Line::from(""),
        Line::from(Span::styled(
            "Enter applies through timedatectl with administrator privileges.",
            muted_text_style(),
        )),
        Line::from(Span::styled(
            "Esc cancels without changing the timezone.",
            muted_text_style(),
        )),
    ];
    let block = Paragraph::new(lines).block(modal_block(" Timezone Password "));
    frame.render_widget(Clear, popup);
    frame.render_widget(block, popup);
}

fn render_time_sync_password_overlay(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let popup = centered_rect(48, 26, area);
    let target = settings
        .language_region
        .pending_ntp_enabled
        .map(|enabled| if enabled { "enable" } else { "disable" })
        .unwrap_or("change");
    let lines = vec![
        Line::from(Span::styled(" Time Sync Change", accent_bold_style())),
        Line::from(""),
        Line::from(format!("Target: {target} time sync")),
        Line::from(""),
        Line::from(Span::styled(
            settings
                .language_region
                .ntp_modal_message
                .clone()
                .unwrap_or_else(|| "Administrator password is required.".to_string()),
            muted_text_style(),
        )),
        Line::from(""),
        Line::from(Span::styled("Password field", selected_item_style())),
        Line::from(format!("[{}]", settings.language_region.masked_password())),
        Line::from(""),
        Line::from(Span::styled(
            "Enter applies through timedatectl with administrator privileges.",
            muted_text_style(),
        )),
        Line::from(Span::styled(
            "Esc cancels without changing time sync.",
            muted_text_style(),
        )),
    ];
    let block = Paragraph::new(lines).block(modal_block(" Time Sync Password "));
    frame.render_widget(Clear, popup);
    frame.render_widget(block, popup);
}

fn render_wifi(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(6),
            Constraint::Length(5),
            Constraint::Min(10),
            Constraint::Length(4),
        ])
        .split(area);

    let active_summary = if let Some(active) = settings.wifi.active_network() {
        format!(
            "Active: {}  •  {}  •  {}  •  {}",
            active.ssid,
            signal_label(active.signal),
            security_label(active.secure),
            saved_label(active)
        )
    } else {
        "Active: No WiFi connection".to_string()
    };
    let hero = vec![
        Line::from(Span::styled(" WiFi", accent_bold_style())),
        Line::from(""),
        Line::from(active_summary),
        Line::from(Span::styled(
            format!(
                "Last scan: {}   Selection: {} ({})",
                settings.wifi.last_scan_label(),
                settings.wifi.selected_network_name(),
                settings.wifi.selected_network_saved_label()
            ),
            muted_text_style(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(hero).block(info_block(" Wireless ")),
        layout[0],
    );

    let selected_summary = if let Some(network) = settings.wifi.selected_network() {
        format!(
            "Selected: {}  •  {}  •  {}  •  {}",
            network.ssid,
            signal_label(network.signal),
            security_label(network.secure),
            saved_label(network)
        )
    } else {
        "Selected: none".to_string()
    };
    let status_lines = vec![
        Line::from(selected_summary),
        Line::from(""),
        Line::from(Span::styled(
            settings.wifi.status.clone(),
            Style::default().add_modifier(Modifier::BOLD),
        )),
    ];
    render_status_panel(frame, layout[1], status_lines);

    let mut list_lines = Vec::new();
    if settings.wifi.networks.is_empty() {
        list_lines.push(Line::from("No WiFi networks loaded yet."));
        list_lines.push(Line::from(""));
        list_lines.push(Line::from(Span::styled(
            "Press Enter or r to scan, then l to work in the WiFi detail pane.",
            muted_text_style(),
        )));
    } else {
        for (index, network) in settings.wifi.networks.iter().enumerate() {
            let marker = if index == settings.wifi.selected_network {
                ">"
            } else {
                " "
            };
            let active = if network.active { "●" } else { " " };
            let line = format!(
                "{marker} {active} {:<26} {:<8} {:<8} {}",
                trimmed_ssid(&network.ssid),
                signal_label(network.signal),
                saved_label(network),
                security_label(network.secure)
            );
            let span = if index == settings.wifi.selected_network {
                Span::styled(line, selected_item_style())
            } else if network.active {
                Span::styled(line, active_item_style())
            } else {
                Span::raw(line)
            };
            list_lines.push(Line::from(span));
        }
    }
    frame.render_widget(
        Paragraph::new(list_lines).block(shell_panel_block(" Available Networks ")),
        layout[2],
    );

    let footer = if settings.wifi.mode == crate::features::settings::state::WifiMode::PasswordPrompt
    {
        vec![
            Line::from(Span::styled(
                " PASSWORD ENTRY ACTIVE ",
                selected_item_style(),
            )),
            Line::from(format!(
                "Network: {}",
                settings
                    .wifi
                    .target_network
                    .as_ref()
                    .map(|network| network.ssid.clone())
                    .unwrap_or_else(|| "<unknown>".to_string())
            )),
            Line::from(format!("Field: [{}]", settings.wifi.masked_password())),
            Line::from(Span::styled(
                "Type the password now. Enter = connect   Backspace = delete   Esc = cancel",
                muted_text_style(),
            )),
        ]
    } else {
        vec![
            Line::from(Span::styled("Detail focus actions:", selected_item_style())),
            Line::from(Span::styled(
                "known networks reconnect first   Enter = connect   x = disconnect   f = forget   r = rescan",
                muted_text_style(),
            )),
        ]
    };
    render_actions_panel(frame, layout[3], footer);

    if settings.wifi.mode == crate::features::settings::state::WifiMode::PasswordPrompt {
        render_wifi_password_overlay(frame, area, settings);
    }
}

fn render_bluetooth(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(5),
            Constraint::Length(3),
            Constraint::Length(4),
            Constraint::Min(8),
            Constraint::Length(4),
        ])
        .split(area);

    let hero = vec![
        Line::from(Span::styled(" Bluetooth", accent_bold_style())),
        Line::from(""),
        Line::from(settings.bluetooth.adapter_name()),
        Line::from(Span::styled(
            format!(
                "{}   •   Last refresh: {}",
                settings.bluetooth.adapter_status_summary(),
                settings.bluetooth.last_refresh_label()
            ),
            muted_text_style(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(hero).block(info_block(" Wireless Devices ")),
        layout[0],
    );

    render_settings_local_tabs(
        frame,
        layout[1],
        " Bluetooth Tabs ",
        &[
            (
                BluetoothTab::Devices.label(),
                settings.bluetooth.active_tab == BluetoothTab::Devices,
            ),
            (
                BluetoothTab::More.label(),
                settings.bluetooth.active_tab == BluetoothTab::More,
            ),
        ],
        settings.bluetooth.focus == BluetoothFocus::Tabs,
        if settings.bluetooth.focus == BluetoothFocus::Tabs {
            "←/→ switch   ↓/Enter open rows"
        } else {
            "← returns to tabs"
        },
    );

    let status_lines = vec![
        Line::from(if settings.bluetooth.focus == BluetoothFocus::Tabs {
            format!("Selected tab: {}", settings.bluetooth.active_tab.label())
        } else {
            settings.bluetooth.selected_row_label()
        }),
        Line::from(""),
        Line::from(Span::styled(
            settings.bluetooth.status.clone(),
            Style::default().add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            settings.bluetooth.scan_activity_note(),
            muted_text_style(),
        )),
        Line::from(Span::styled(
            settings.bluetooth.nearby_truth_summary(),
            muted_text_style(),
        )),
    ];
    render_status_panel(frame, layout[2], status_lines);

    if !settings.bluetooth.state.service_available || !settings.bluetooth.adapter_available() {
        let lines = vec![
            Line::from(Span::styled(
                "Bluetooth controls are unavailable",
                accent_bold_style(),
            )),
            Line::from(""),
            Line::from(settings.bluetooth.unavailable_message()),
            Line::from(""),
            Line::from(Span::styled(
                "This page stays honest: no nearby devices or connect controls are shown until BlueZ and a Bluetooth adapter are both available.",
                muted_text_style(),
            )),
        ];
        frame.render_widget(
            Paragraph::new(lines).block(shell_panel_block(" Bluetooth ")),
            layout[3],
        );
    } else {
        let columns = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(100)])
            .split(layout[3]);
        let (title, lines) = match settings.bluetooth.active_tab {
            BluetoothTab::Devices => (" Devices ", bluetooth_devices_lines(settings)),
            BluetoothTab::More => (" More ", bluetooth_more_lines(settings)),
        };
        frame.render_widget(
            Paragraph::new(lines).block(shell_panel_block(title)),
            columns[0],
        );
    }

    let footer = vec![
        Line::from(Span::styled("Bluetooth actions:", selected_item_style())),
        Line::from(Span::styled(
            if settings.bluetooth.focus == BluetoothFocus::Tabs {
                "←/→ views   ↓/Enter rows   Tab tabs   Esc back   r refresh"
            } else {
                "↑↓ rows   Enter act   t toggle   ← views   Esc back   r refresh"
            },
            muted_text_style(),
        )),
    ];
    render_actions_panel(frame, layout[4], footer);
}

fn bluetooth_devices_lines(settings: &SettingsState) -> Vec<Line<'static>> {
    let powered = settings
        .bluetooth
        .adapter_powered()
        .map(|powered| if powered { "On" } else { "Off" })
        .unwrap_or("Unknown");
    let scanning = settings
        .bluetooth
        .adapter_discovering()
        .map(|_| {
            if settings.bluetooth.effective_scanning_active() {
                "On"
            } else {
                "Off"
            }
        })
        .unwrap_or("Unknown");
    let mut lines = vec![
        Line::from(Span::styled("Connect devices", accent_bold_style())),
        Line::from(Span::styled(
            "Turn Bluetooth on, scan here, and watch nearby devices appear below.",
            muted_text_style(),
        )),
        Line::from(""),
        power_control_line(
            bluetooth_rows_active(settings) && settings.bluetooth.is_selected_adapter_power_row(),
            format!("Bluetooth power: {powered}"),
        ),
        power_control_line(
            bluetooth_rows_active(settings) && settings.bluetooth.is_selected_scanning_row(),
            format!("Scanning: {scanning}"),
        ),
        power_control_line(
            bluetooth_rows_active(settings) && settings.bluetooth.is_selected_discoverable_row(),
            format!(
                "Let other devices find this laptop: {}",
                settings
                    .bluetooth
                    .adapter_discoverable()
                    .map(|discoverable| if discoverable { "On" } else { "Off" })
                    .unwrap_or("Unknown")
            ),
        ),
        power_control_line(
            bluetooth_rows_active(settings) && settings.bluetooth.is_selected_pairable_row(),
            format!(
                "Accept new pairing requests: {}",
                settings
                    .bluetooth
                    .adapter_pairable()
                    .map(|pairable| if pairable { "On" } else { "Off" })
                    .unwrap_or("Unknown")
            ),
        ),
    ];

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        format!(
            "Nearby devices ({})",
            settings.bluetooth.pairable_nearby_count()
        ),
        accent_bold_style(),
    )));
    let pairable_devices = settings.bluetooth.pairable_nearby_devices();
    if pairable_devices.is_empty() {
        lines.push(Line::from("No devices are ready to pair yet."));
        lines.push(Line::from(Span::styled(
            if settings.bluetooth.effective_scanning_active() {
                "Keep phones and accessories on their Bluetooth pairing screen while this temporary scan runs."
            } else {
                "Start a scan, then keep phones and accessories on their Bluetooth pairing screen."
            },
            muted_text_style(),
        )));
    } else {
        for (index, device) in pairable_devices.iter().enumerate() {
            let selected = bluetooth_rows_active(settings)
                && settings.bluetooth.is_selected_nearby_device_row(index);
            let line = format!(
                "{} {}  {}",
                if selected { ">" } else { " " },
                trimmed_bluetooth_label(&bluetooth_device_label(device)),
                bluetooth_nearby_state_label(device)
            );
            lines.push(Line::from(if selected {
                Span::styled(line, selected_item_style())
            } else {
                Span::raw(line)
            }));
            if selected {
                lines.push(Line::from(Span::styled(
                    format!("   {}", bluetooth_device_state_summary(device)),
                    muted_text_style(),
                )));
            }
        }
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        format!(
            "Known devices ({})",
            settings.bluetooth.paired_devices().len()
        ),
        accent_bold_style(),
    )));
    if settings.bluetooth.paired_devices().is_empty() {
        lines.push(Line::from("No known Bluetooth devices found."));
    } else {
        for (index, device) in settings.bluetooth.paired_devices().iter().enumerate() {
            let selected = bluetooth_rows_active(settings)
                && settings.bluetooth.is_selected_paired_device_row(index);
            let active = if device.connected { "●" } else { " " };
            let line = format!(
                "{} {} {:<24} {}",
                if selected { ">" } else { " " },
                active,
                trimmed_bluetooth_label(&bluetooth_device_label(device)),
                bluetooth_paired_action_label(device)
            );
            let span = if selected {
                Span::styled(line, selected_item_style())
            } else if device.connected {
                Span::styled(line, active_item_style())
            } else {
                Span::raw(line)
            };
            lines.push(Line::from(span));
            if selected {
                lines.push(Line::from(Span::styled(
                    format!("   {}", bluetooth_device_state_summary(device)),
                    muted_text_style(),
                )));
            }
        }
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Known devices stay below nearby results so scanning and discovery make sense in one place.",
        muted_text_style(),
    )));
    lines.push(Line::from(Span::styled(
        "Discoverable and pairing controls stay near the top because they are part of the same device-setup flow.",
        muted_text_style(),
    )));

    lines
}

fn bluetooth_more_lines(settings: &SettingsState) -> Vec<Line<'static>> {
    let mut lines = Vec::new();

    if settings.bluetooth.paired_devices().is_empty() {
        lines.push(Line::from("No known Bluetooth devices found."));
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "More Bluetooth options will appear here once devices have been paired.",
            muted_text_style(),
        )));
        return lines;
    }

    lines.push(Line::from(Span::styled(
        "More Bluetooth controls",
        accent_bold_style(),
    )));
    lines.push(Line::from(Span::styled(
        "Lower-frequency controls live here so the main Devices tab can stay focused on scanning, discovery, and connecting.",
        muted_text_style(),
    )));
    lines.push(Line::from(""));
    lines.push(power_control_line(
        bluetooth_rows_active(settings) && settings.bluetooth.is_selected_discoverable_row(),
        format!(
            "Discoverable: {}",
            settings
                .bluetooth
                .adapter_discoverable()
                .map(|discoverable| if discoverable { "On" } else { "Off" })
                .unwrap_or("Unknown")
        ),
    ));
    lines.push(power_control_line(
        bluetooth_rows_active(settings) && settings.bluetooth.is_selected_pairable_row(),
        format!(
            "Pairable: {}",
            settings
                .bluetooth
                .adapter_pairable()
                .map(|pairable| if pairable { "On" } else { "Off" })
                .unwrap_or("Unknown")
        ),
    ));
    lines.push(Line::from(""));

    for (index, device) in settings.bluetooth.paired_devices().iter().enumerate() {
        let trust_selected = bluetooth_rows_active(settings)
            && settings
                .bluetooth
                .is_selected_paired_device_trust_row(index);
        lines.push(Line::from(format!(
            "{:<24} {}",
            trimmed_bluetooth_label(&bluetooth_device_label(device)),
            bluetooth_nearby_state_label(device)
        )));
        lines.push(Line::from(Span::styled(
            format!("   {}", bluetooth_device_state_summary(device)),
            muted_text_style(),
        )));
        lines.push(Line::from(if trust_selected {
            Span::styled(
                format!("> Trust: {}", if device.trusted { "On" } else { "Off" }),
                selected_item_style(),
            )
        } else {
            Span::styled(
                format!("  Trust: {}", if device.trusted { "On" } else { "Off" }),
                muted_text_style(),
            )
        }));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Discoverable and Pairable stay here as backup controls too, so the Devices page can stay friendly while advanced device housekeeping remains available.",
        muted_text_style(),
    )));

    lines
}

fn bluetooth_paired_action_label(
    device: &crate::services::bluetooth::BluetoothDevice,
) -> &'static str {
    if device.connected {
        "disconnect"
    } else if device.service_uuids.is_empty() {
        "no active service"
    } else {
        "connect"
    }
}

fn bluetooth_nearby_state_label(
    device: &crate::services::bluetooth::BluetoothDevice,
) -> &'static str {
    if device.connected {
        "Connected"
    } else if device.paired && device.trusted {
        "Known device"
    } else if device.paired {
        "Known device"
    } else {
        "Available nearby"
    }
}

fn render_display(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(6),
            Constraint::Length(5),
            Constraint::Min(12),
            Constraint::Length(5),
        ])
        .split(area);

    let total_displays = settings
        .display
        .detected
        .as_ref()
        .map(|state| state.displays.len())
        .unwrap_or(0);
    let enabled_displays = settings.display.enabled_count();
    let dirty_marker = if settings.display.dirty() {
        "staged changes pending"
    } else {
        "no staged changes"
    };

    let hero = vec![
        Line::from(Span::styled(" Display", accent_bold_style())),
        Line::from(""),
        Line::from(format!(
            "Connected: {total_displays}  •  enabled: {enabled_displays}  •  {}",
            match settings.display.mode {
                DisplayMode::PreviewActive => "preview live",
                DisplayMode::Browse => dirty_marker,
            }
        )),
        Line::from(Span::styled(
            format!(
                "Last refresh: {}   Selection: {}",
                settings.display.last_refresh_label(),
                settings.display.selected_display_name()
            ),
            muted_text_style(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(hero).block(info_block(" Connected Displays ")),
        layout[0],
    );

    let selected_summary = if let (Some(display), Some(config)) = (
        settings.display.selected_display(),
        settings.display.selected_config(),
    ) {
        let mode = selected_mode_for_display(display, config)
            .map(display_mode_label)
            .unwrap_or_else(|| "mode unavailable".to_string());
        format!(
            "Selected: {}  •  {}  •  {}  •  {}",
            trimmed_display_label(&display.label),
            if config.enabled {
                "enabled"
            } else {
                "disabled"
            },
            mode,
            scale_label(config.scale)
        )
    } else {
        "Selected: none".to_string()
    };
    let status_lines = vec![
        Line::from(selected_summary),
        Line::from(""),
        Line::from(Span::styled(
            settings.display.status.clone(),
            Style::default().add_modifier(Modifier::BOLD),
        )),
    ];
    render_status_panel(frame, layout[1], status_lines);

    render_display_workspace(frame, layout[2], settings);

    let footer = match settings.display.mode {
        DisplayMode::PreviewActive => vec![
            Line::from(Span::styled(
                " DISPLAY PREVIEW LIVE ",
                selected_item_style(),
            )),
            Line::from(Span::styled(
                "The staged layout is active at runtime only.",
                muted_text_style(),
            )),
            Line::from(Span::styled(
                "Press a to persist the preview or v/Esc to revert to the prior runtime state.",
                muted_text_style(),
            )),
        ],
        DisplayMode::Browse => vec![
            Line::from(Span::styled("Detail focus actions:", selected_item_style())),
            Line::from(Span::styled(
                if settings.display.has_multiple_resolution_choices() {
                    "R = resolution picker   F = refresh picker   S = scale picker   E = enable/disable   Enter = preview"
                } else {
                    "F = refresh picker   S = scale picker   E = enable/disable   Enter = preview"
                },
                muted_text_style(),
            )),
            Line::from(Span::styled(
                "A = persist preview   V = revert preview   orientation is shown honestly and not faked in this first pass.",
                muted_text_style(),
            )),
        ],
    };
    render_actions_panel(frame, layout[3], footer);

    if settings.display.dialog != DisplayDialog::None {
        render_display_picker_overlay(frame, area, settings);
    }
}

fn render_power(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let has_care = settings.power.has_battery_care_section();
    let has_health = settings.power.has_battery_health_section();
    let has_advanced = settings.power.has_advanced_features_section();

    let mut constraints = vec![
        Constraint::Length(6),
        Constraint::Length(5),
        Constraint::Min(12),
    ];
    if has_health || has_advanced {
        constraints.push(Constraint::Length(4));
    }
    constraints.push(Constraint::Length(4));

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);

    let hero = vec![
        Line::from(Span::styled(" Power", accent_bold_style())),
        Line::from(""),
        Line::from(settings.power.battery_summary()),
        Line::from(Span::styled(
            format!(
                "{}   •   {}   •   Power mode: {}   •   Last refresh: {}",
                settings.power.ac_summary(),
                settings.power.charging_now_label(),
                settings.power.current_profile_label(),
                settings.power.last_refresh_label()
            ),
            muted_text_style(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(hero).block(info_block(" Battery Status ")),
        layout[0],
    );

    let status_lines = vec![
        Line::from(Span::styled(
            settings.power.status.clone(),
            Style::default().add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
        Line::from(Span::styled(
            "Choose a row with ↑↓, adjust with ←/→, and apply battery care once when ready.",
            muted_text_style(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(status_lines).block(shell_panel_block(" Activity ")),
        layout[1],
    );

    let workspace_columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints(if has_care {
            [Constraint::Percentage(40), Constraint::Percentage(60)]
        } else {
            [Constraint::Percentage(100), Constraint::Percentage(0)]
        })
        .split(layout[2]);

    frame.render_widget(
        Paragraph::new(power_profile_lines(settings)).block(shell_panel_block(" Power Mode ")),
        workspace_columns[0],
    );

    if has_care {
        frame.render_widget(
            Paragraph::new(power_battery_care_lines(settings))
                .block(shell_panel_block(" Battery Care ")),
            workspace_columns[1],
        );
    }

    let mut next_index = 3;
    if has_health || has_advanced {
        frame.render_widget(
            Paragraph::new(power_compact_device_lines(settings))
                .block(shell_panel_block(" Device Features ")),
            layout[next_index],
        );
        next_index += 1;
    }

    let footer = vec![
        Line::from(Span::styled(
            "Power section controls:",
            selected_item_style(),
        )),
        Line::from(Span::styled(
            "↑↓ = move   Enter = open/apply   Space = toggle protection   A = apply   r = refresh",
            muted_text_style(),
        )),
    ];
    render_actions_panel(frame, layout[next_index], footer);

    if settings.power.dialog != PowerDialog::None {
        render_power_overlay(frame, area, settings);
    }
}

fn power_profile_lines(settings: &SettingsState) -> Vec<Line<'static>> {
    let mut lines = Vec::new();

    if settings.power.available_profiles().is_empty() {
        lines.push(Line::from("No power modes loaded yet."));
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "Press r to load power information, then use ↑↓ and → to change the active mode.",
            muted_text_style(),
        )));
        return lines;
    }

    for (index, option) in settings.power.available_profiles().iter().enumerate() {
        let marker = if settings.power.is_selected_profile_row(index) {
            ">"
        } else {
            " "
        };
        let active = if option.is_active { "●" } else { " " };
        let line = format!(
            "{marker} {active} {:<16} {}",
            power_profile_label(&option.profile),
            if option.is_active {
                "active now"
            } else {
                "available"
            }
        );
        let span = if settings.power.is_selected_profile_row(index) {
            Span::styled(line, selected_item_style())
        } else if option.is_active {
            Span::styled(line, active_item_style())
        } else {
            Span::raw(line)
        };
        lines.push(Line::from(span));
    }

    lines
}

fn power_battery_care_lines(settings: &SettingsState) -> Vec<Line<'static>> {
    if !settings.power.has_battery_care_section() {
        return vec![Line::from(
            "This laptop does not report hardware battery protection controls.",
        )];
    }

    let Some(enabled) = settings.power.battery_protection_enabled() else {
        return vec![Line::from(
            "This laptop does not report hardware battery protection controls.",
        )];
    };

    let mut lines = Vec::new();
    if let Some(active_setting) = settings.power.battery_care_status_label() {
        lines.push(Line::from(active_setting));
    }
    if let Some(pending_setting) = settings.power.staged_battery_care_label() {
        lines.push(Line::from(Span::styled(
            pending_setting,
            muted_text_style(),
        )));
    }
    lines.push(Line::from(Span::styled(
        format!(
            "Status: {}{}",
            if settings.power.battery_care_verified() {
                "fully verified"
            } else {
                "hardware fallback"
            },
            if settings.power.battery_care_requires_admin() {
                "   •   admin needed to apply"
            } else {
                ""
            }
        ),
        muted_text_style(),
    )));
    lines.push(Line::from(""));

    lines.push(power_control_line(
        settings.power.is_selected_battery_protection_row(),
        format!("Battery Protection: {}", if enabled { "ON" } else { "OFF" }),
    ));
    lines.push(power_control_line(
        settings.power.is_selected_max_charge_row(),
        format!(
            "Max charge: {}%",
            settings.power.displayed_max_charge().unwrap_or(100)
        ),
    ));
    lines.push(power_control_line(
        settings.power.is_selected_resume_below_row(),
        format!(
            "Resume charging below: {}%",
            settings.power.displayed_resume_below().unwrap_or(95)
        ),
    ));
    lines.push(Line::from(""));
    lines.push(power_control_line(
        settings.power.is_selected_apply_battery_care_row(),
        if settings.power.battery_care_dirty() {
            "Apply changes".to_string()
        } else {
            "No staged changes".to_string()
        },
    ));
    lines.push(Line::from(""));

    if let Some(summary) = settings.power.battery_care_summary() {
        lines.push(Line::from(summary));
    }

    lines.push(Line::from(Span::styled(
        "Space toggles protection. Enter opens a picker for the numbers. Apply once when you are ready.",
        muted_text_style(),
    )));

    lines
}

fn power_compact_device_lines(settings: &SettingsState) -> Vec<Line<'static>> {
    let mut lines = Vec::new();

    if let Some(health) = settings.power.battery_health() {
        let mut summary_bits = Vec::new();
        if let Some(health_value) = &health.health {
            summary_bits.push(format!("Health: {health_value}"));
        }
        if let Some(cycle_count) = health.cycle_count {
            summary_bits.push(format!("Cycles: {cycle_count}"));
        }
        if let Some(capacity_level) = &health.capacity_level {
            summary_bits.push(format!("Capacity: {capacity_level}"));
        }
        if !summary_bits.is_empty() {
            lines.push(Line::from(summary_bits.join("   •   ")));
        }
    }

    if let Some(capabilities) = settings.power.capabilities() {
        if !capabilities.profile_actions.is_empty() {
            let labels = capabilities
                .profile_actions
                .iter()
                .map(|action| human_power_action_label(action.name.as_str()))
                .collect::<Vec<_>>()
                .join("   •   ");
            lines.push(Line::from(Span::styled(
                format!("Detected extra device features: {labels}"),
                muted_text_style(),
            )));
        }
        if let Some(battery_aware) = capabilities.battery_aware_profiles {
            lines.push(Line::from(Span::styled(
                if battery_aware {
                    "Battery-aware profile behavior is available."
                } else {
                    "Battery-aware profile behavior is not exposed."
                },
                muted_text_style(),
            )));
        }
    }

    if lines.is_empty() {
        lines.push(Line::from(Span::styled(
            "No extra hardware-specific power details are exposed here yet.",
            muted_text_style(),
        )));
    }

    lines
}

fn human_power_action_label(name: &str) -> String {
    match name {
        "trickle_charge" => "Firmware battery care feature".to_string(),
        "amdgpu_panel_power" => "Panel power saving".to_string(),
        "amdgpu_dpm" => "GPU power management".to_string(),
        other => other.replace('_', " "),
    }
}

fn render_power_overlay(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    match settings.power.dialog {
        PowerDialog::ThresholdPasswordPrompt => {
            render_power_password_overlay(frame, area, settings);
        }
        PowerDialog::ThresholdValuePicker { field, selected } => {
            render_power_threshold_picker_overlay(frame, area, settings, field, selected);
        }
        PowerDialog::None => {}
    }
}

fn render_power_password_overlay(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let popup = centered_rect(44, 24, area);
    let lines = vec![
        Line::from(Span::styled(" Battery Care", accent_bold_style())),
        Line::from(""),
        Line::from("Apply battery care changes"),
        Line::from(""),
        Line::from(Span::styled("Password field", selected_item_style())),
        Line::from(format!("[{}]", settings.power.masked_password())),
        Line::from(""),
        Line::from(Span::styled(
            "Enter confirms the staged change.",
            muted_text_style(),
        )),
        Line::from(Span::styled(
            "Esc cancels and returns to Battery Care.",
            muted_text_style(),
        )),
    ];
    let block = Paragraph::new(lines).block(modal_block(" Battery Care Password "));
    frame.render_widget(Clear, popup);
    frame.render_widget(block, popup);
}

fn render_power_threshold_picker_overlay(
    frame: &mut Frame<'_>,
    area: Rect,
    settings: &SettingsState,
    field: PowerThresholdField,
    selected: usize,
) {
    let popup = centered_rect(44, 40, area);
    let values = match field {
        PowerThresholdField::ResumeBelow => (50..=settings
            .power
            .displayed_max_charge()
            .unwrap_or(95)
            .saturating_sub(5)
            .max(50))
            .step_by(5)
            .collect::<Vec<_>>(),
        PowerThresholdField::MaxCharge => {
            ((settings.power.displayed_resume_below().unwrap_or(75) + 5).max(60)..=100)
                .step_by(5)
                .collect::<Vec<_>>()
        }
    };

    let mut lines = vec![
        Line::from(Span::styled(
            match field {
                PowerThresholdField::ResumeBelow => " Resume Charging Below",
                PowerThresholdField::MaxCharge => " Max Charge",
            },
            accent_bold_style(),
        )),
        Line::from(""),
    ];

    for (index, value) in values.iter().enumerate() {
        let line = format!("{} {}%", if index == selected { ">" } else { " " }, value);
        lines.push(Line::from(if index == selected {
            Span::styled(line, selected_item_style())
        } else {
            Span::raw(line)
        }));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Enter selects this value. Esc returns to Battery Care.",
        muted_text_style(),
    )));

    let block = Paragraph::new(lines).block(modal_block(" Battery Care Picker "));
    frame.render_widget(Clear, popup);
    frame.render_widget(block, popup);
}

fn power_control_line(selected: bool, text: String) -> Line<'static> {
    let line = format!("{} {}", if selected { ">" } else { " " }, text);
    Line::from(if selected {
        Span::styled(line, selected_item_style())
    } else {
        Span::raw(line)
    })
}

fn render_display_workspace(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
        .split(area);

    render_display_controls(frame, columns[0], settings);

    let display_count = settings
        .display
        .detected
        .as_ref()
        .map(|state| state.displays.len())
        .unwrap_or(0);
    if display_count <= 1 {
        render_single_display_help(frame, columns[1], settings);
    } else {
        render_display_list(frame, columns[1], settings);
    }
}

fn render_display_controls(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let mut lines = Vec::new();
    let Some(display) = settings.display.selected_display() else {
        lines.push(Line::from("No display data loaded yet."));
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "Press Enter or r to inspect the current display state.",
            muted_text_style(),
        )));
        frame.render_widget(
            Paragraph::new(lines).block(shell_panel_block(" Display Controls ")),
            area,
        );
        return;
    };
    let Some(config) = settings.display.selected_config() else {
        frame.render_widget(
            Paragraph::new("No display config staged.")
                .block(shell_panel_block(" Display Controls ")),
            area,
        );
        return;
    };

    let selected_mode = selected_mode_for_display(display, config);
    let resolution = selected_mode
        .map(|mode| format!("{} x {}", mode.width, mode.height))
        .unwrap_or_else(|| "Unavailable".to_string());
    let refresh = selected_mode
        .map(|mode| format!("{:.2} Hz", mode.refresh_hz))
        .unwrap_or_else(|| "Unavailable".to_string());

    lines.push(Line::from(Span::styled(
        if settings
            .display
            .detected
            .as_ref()
            .map(|state| state.displays.len())
            .unwrap_or(0)
            <= 1
        {
            " Single-display controls"
        } else {
            " Selected display controls"
        },
        accent_bold_style(),
    )));
    lines.push(Line::from(""));
    lines.push(info_line("Display", &display.label));
    lines.push(info_line(
        "Enabled",
        if config.enabled {
            "Yes  (E toggles)"
        } else {
            "No   (E toggles)"
        },
    ));
    let resolution_value = if settings.display.has_multiple_resolution_choices() {
        format!("{resolution}  (R)")
    } else {
        format!("{resolution}  (fixed / native)")
    };
    lines.push(info_line("Resolution", &resolution_value));
    let refresh_value = if settings.display.has_multiple_refresh_choices() {
        format!("{refresh}  (F)")
    } else {
        refresh
    };
    lines.push(info_line("Refresh rate", &refresh_value));
    lines.push(info_line(
        "Scale",
        &format!("{}  (S)", scale_value_label(config.scale.or(display.scale))),
    ));
    lines.push(info_line(
        "Orientation",
        "Not exposed yet in this first pass",
    ));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        if settings.display.mode == DisplayMode::PreviewActive {
            "Preview is live right now. Accept with a or revert with v."
        } else if settings.display.dirty() {
            "Changes are staged only. Press Enter to preview them safely."
        } else if !settings.display.has_multiple_resolution_choices() {
            "This panel has one native resolution. Use refresh and scale for the practical adjustments."
        } else {
            "Change a field, then press Enter to preview before saving."
        },
        muted_text_style(),
    )));

    frame.render_widget(
        Paragraph::new(lines).block(shell_panel_block(" Display Controls ")),
        area,
    );
}

fn render_display_list(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let mut list_lines = Vec::new();
    if let Some(state) = &settings.display.detected {
        list_lines.push(Line::from(Span::styled(
            "Connected displays",
            accent_bold_style(),
        )));
        list_lines.push(Line::from(""));
        for (index, display) in state.displays.iter().enumerate() {
            let marker = if index == settings.display.selected_display {
                ">"
            } else {
                " "
            };
            let config = settings.display.pending.get(index);
            let mode = config
                .and_then(|config| selected_mode_for_display(display, config))
                .map(display_mode_compact)
                .unwrap_or_else(|| "auto".to_string());
            let line = format!(
                "{marker} {:<20} {:<8} {:<14}",
                trimmed_display_label(&display.label),
                if config
                    .map(|config| config.enabled)
                    .unwrap_or(display.is_enabled)
                {
                    "enabled"
                } else {
                    "disabled"
                },
                mode
            );
            let span = if index == settings.display.selected_display {
                Span::styled(line, selected_item_style())
            } else {
                Span::raw(line)
            };
            list_lines.push(Line::from(span));
        }
        list_lines.push(Line::from(""));
        list_lines.push(Line::from(Span::styled(
            "Use ↑/↓ to pick a display, then edit its fields on the left.",
            muted_text_style(),
        )));
    }
    frame.render_widget(
        Paragraph::new(list_lines).block(shell_panel_block(" Connected Displays ")),
        area,
    );
}

fn render_single_display_help(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let lines = vec![
        Line::from(Span::styled(" Normal display tasks", accent_bold_style())),
        Line::from(""),
        Line::from("Resolution + refresh:"),
        Line::from(Span::styled(
            if settings.display.has_multiple_resolution_choices() {
                "Press R for resolutions, then F for refresh rates valid for that resolution."
            } else {
                "This panel exposes one native resolution, so refresh becomes the adjustable display-timing control."
            },
            muted_text_style(),
        )),
        Line::from("Scale:"),
        Line::from(Span::styled(
            "Press S to open scale choices.",
            muted_text_style(),
        )),
        Line::from("Apply safely:"),
        Line::from(Span::styled(
            "Press Enter to preview, A to keep it, or V to revert.",
            muted_text_style(),
        )),
        Line::from(""),
        Line::from(Span::styled(
            if settings.display.dirty() {
                "You have staged changes waiting for preview."
            } else {
                "This page is simplified for single-display systems."
            },
            muted_text_style(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines).block(shell_panel_block(" Single Display ")),
        area,
    );
}

fn render_display_picker_overlay(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let popup = centered_rect(68, 54, area);
    let lines = match settings.display.dialog {
        DisplayDialog::ResolutionPicker { selected } => {
            let mut lines = vec![
                Line::from(Span::styled(" Resolution Picker", accent_bold_style())),
                Line::from(""),
            ];
            for (index, choice) in settings.display.resolution_choices().iter().enumerate() {
                let marker = if index == selected { "> " } else { "  " };
                let mut tags = Vec::new();
                if choice.is_current {
                    tags.push("current");
                }
                if choice.is_preferred {
                    tags.push("preferred");
                }
                let suffix = if tags.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", tags.join(", "))
                };
                let line = format!(
                    "{marker}{:>4} x {:<4}{}",
                    choice.width, choice.height, suffix
                );
                lines.push(Line::from(if index == selected {
                    Span::styled(line, selected_item_style())
                } else {
                    Span::raw(line)
                }));
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "Preferred marks the native choice. Current marks the active runtime choice.",
                muted_text_style(),
            )));
            lines
        }
        DisplayDialog::RefreshPicker { selected } => {
            let mut lines = vec![
                Line::from(Span::styled(" Refresh Picker", accent_bold_style())),
                Line::from(""),
            ];
            for (index, mode) in settings.display.refresh_choices().iter().enumerate() {
                let marker = if index == selected { "> " } else { "  " };
                let mut tags = Vec::new();
                if mode.is_current {
                    tags.push("current");
                }
                if mode.is_preferred {
                    tags.push("preferred");
                }
                let suffix = if tags.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", tags.join(", "))
                };
                let line = format!("{marker}{:>6.2} Hz{}", mode.refresh_hz, suffix);
                lines.push(Line::from(if index == selected {
                    Span::styled(line, selected_item_style())
                } else {
                    Span::raw(line)
                }));
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "Only refresh rates valid for the selected resolution are shown here.",
                muted_text_style(),
            )));
            lines
        }
        DisplayDialog::ScalePicker { selected } => {
            let mut lines = vec![
                Line::from(Span::styled(" Scale Picker", accent_bold_style())),
                Line::from(""),
            ];
            for (index, scale) in settings.display.scale_choices().iter().enumerate() {
                let marker = if index == selected { "> " } else { "  " };
                let line = format!("{marker}{scale:.2}x");
                lines.push(Line::from(if index == selected {
                    Span::styled(line, selected_item_style())
                } else {
                    Span::raw(line)
                }));
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                "Choose a scale, then preview the staged display change safely.",
                muted_text_style(),
            )));
            lines
        }
        DisplayDialog::None => return,
    };

    let block = Paragraph::new(lines).block(modal_block(" Display Picker "));
    frame.render_widget(Clear, popup);
    frame.render_widget(block, popup);
}

fn signal_label(signal: u8) -> &'static str {
    match signal {
        0..=25 => "weak",
        26..=50 => "fair",
        51..=75 => "good",
        _ => "strong",
    }
}

fn security_label(secure: bool) -> &'static str {
    if secure {
        "secured"
    } else {
        "open"
    }
}

fn saved_label(network: &aios_net::network::Network) -> &'static str {
    if network.saved_connection.is_some() {
        "saved"
    } else {
        "new"
    }
}

fn display_mode_label(mode: &aios_display_tool::model::DisplayMode) -> String {
    format!("{}x{} @ {:.2} Hz", mode.width, mode.height, mode.refresh_hz)
}

fn display_mode_compact(mode: &aios_display_tool::model::DisplayMode) -> String {
    format!("{}x{}@{:.0}", mode.width, mode.height, mode.refresh_hz)
}

fn scale_label(scale: Option<f32>) -> String {
    scale
        .map(|scale| format!("scale {scale:.2}"))
        .unwrap_or_else(|| "scale auto".to_string())
}

fn scale_value_label(scale: Option<f32>) -> String {
    scale
        .map(|scale| format!("{scale:.2}"))
        .unwrap_or_else(|| "Auto".to_string())
}

fn selected_mode_for_display<'a>(
    display: &'a aios_display_tool::model::DisplayInfo,
    config: &'a aios_display_tool::model::DisplayConfig,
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

fn trimmed_display_label(label: &str) -> String {
    const MAX: usize = 22;
    let count = label.chars().count();
    if count <= MAX {
        format!("{label:<MAX$}")
    } else {
        let mut trimmed = label
            .chars()
            .take(MAX.saturating_sub(3))
            .collect::<String>();
        trimmed.push_str("...");
        trimmed
    }
}

fn trimmed_bluetooth_label(label: &str) -> String {
    const MAX: usize = 24;
    let count = label.chars().count();
    if count <= MAX {
        format!("{label:<MAX$}")
    } else {
        let mut trimmed = label
            .chars()
            .take(MAX.saturating_sub(3))
            .collect::<String>();
        trimmed.push_str("...");
        trimmed
    }
}

fn trimmed_ssid(ssid: &str) -> String {
    const MAX: usize = 26;
    let count = ssid.chars().count();
    if count <= MAX {
        format!("{ssid:<MAX$}")
    } else {
        let mut trimmed = ssid.chars().take(MAX.saturating_sub(3)).collect::<String>();
        trimmed.push_str("...");
        trimmed
    }
}

fn render_wifi_password_overlay(frame: &mut Frame<'_>, area: Rect, settings: &SettingsState) {
    let popup = centered_rect(68, 34, area);
    let target = settings
        .wifi
        .target_network
        .as_ref()
        .map(|network| network.ssid.clone())
        .unwrap_or_else(|| "<unknown>".to_string());
    let lines = vec![
        Line::from(Span::styled(" WiFi Password", accent_bold_style())),
        Line::from(""),
        Line::from(format!("Network: {target}")),
        Line::from(""),
        Line::from(Span::styled("Password field", selected_item_style())),
        Line::from(format!("[{}]", settings.wifi.masked_password())),
        Line::from(""),
        Line::from(Span::styled(
            "Type the password now, then press Enter to connect.",
            muted_text_style(),
        )),
        Line::from(Span::styled(
            "Esc cancels without leaving the WiFi page.",
            muted_text_style(),
        )),
    ];
    let block = Paragraph::new(lines).block(
        Block::default()
            .title(" WiFi Password ")
            .borders(Borders::ALL)
            .border_style(Style::default().add_modifier(Modifier::BOLD)),
    );
    frame.render_widget(Clear, popup);
    frame.render_widget(block, popup);
}

fn centered_rect(percent_x: u16, percent_y: u16, area: Rect) -> Rect {
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vertical[1])[1]
}

fn info_line(label: &str, value: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label:<16}"), muted_text_style()),
        Span::raw(value.to_string()),
    ])
}

fn control_value_line(selected: bool, label: &str, value: &str) -> Line<'static> {
    let line = format!("{} {label:<15}{value}", if selected { ">" } else { " " });
    Line::from(if selected {
        Span::styled(line, selected_item_style())
    } else {
        Span::styled(line, active_item_style())
    })
}

fn selectable_info_line(selected: bool, label: &str, value: &str) -> Line<'static> {
    let line = format!("{} {label:<15}{value}", if selected { ">" } else { " " });
    Line::from(if selected {
        Span::styled(line, selected_item_style())
    } else {
        Span::raw(line)
    })
}

fn option_label(value: &Option<String>) -> String {
    value.clone().unwrap_or_else(|| "unknown".to_string())
}
