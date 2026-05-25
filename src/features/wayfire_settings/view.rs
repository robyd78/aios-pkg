use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use crate::{
    features::wayfire_settings::state::{WayfireSettingsDialog, WayfireSettingsState},
    hub::controls::{
        preset_row, read_only_row, render_confirmation_modal, scroll_offset, section_gap,
        section_header, stepped_slider_bar, toggle_row, ConfirmModal, ControlRow, SliderStep,
        SteppedSlider,
    },
    hub::shell::{accent_bold_style, active_item_style, muted_text_style, shell_panel_block},
    services::wayfire_config::WayfireConfigSnapshot,
    services::wayfire_config::WorkspaceSpeedPreset,
};

pub fn render(frame: &mut Frame<'_>, area: Rect, state: &WayfireSettingsState) {
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4),
            Constraint::Length(5),
            Constraint::Min(10),
        ])
        .split(area);

    render_hero(frame, sections[0]);
    render_summary(frame, sections[1], &state.snapshot);
    render_control_surface(frame, sections[2], state);
    render_animation_confirm(frame, area, state);
    render_wobbly_confirm(frame, area, state);
    render_workspace_speed_confirm(frame, area, state);
    render_workspace_wraparound_confirm(frame, area, state);
    render_cube_confirm(frame, area, state);
}

fn render_hero(frame: &mut Frame<'_>, area: Rect) {
    let lines = vec![
        Line::from(Span::styled(" Desktop Shell", accent_bold_style())),
        Line::from("Inspect the active Wayfire desktop configuration before AIOS manages it."),
        Line::from(Span::styled(
            "Safe controls with backup. No raw editor or live reload.",
            muted_text_style(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines).block(shell_panel_block(" Wayfire Settings ")),
        area,
    );
}

fn render_summary(frame: &mut Frame<'_>, area: Rect, snapshot: &WayfireConfigSnapshot) {
    let lines = vec![
        Line::from(vec![
            Span::styled("Config path: ", muted_text_style()),
            Span::raw(snapshot.config_path.display().to_string()),
        ]),
        Line::from(vec![
            Span::styled("Config status: ", muted_text_style()),
            Span::styled(snapshot.status.label(), active_item_style()),
        ]),
        Line::from(vec![
            Span::styled("Reload support: ", muted_text_style()),
            Span::raw(snapshot.reload_support.clone()),
        ]),
        Line::from(vec![
            Span::styled("Enabled plugins: ", muted_text_style()),
            Span::raw(snapshot.enabled_plugins.len().to_string()),
            Span::styled("   [command]: ", muted_text_style()),
            Span::raw(if snapshot.command_section_present {
                "present"
            } else {
                "missing"
            }),
        ]),
    ];
    frame.render_widget(
        Paragraph::new(lines).block(shell_panel_block(" Summary ")),
        area,
    );
}

fn render_control_surface(frame: &mut Frame<'_>, area: Rect, state: &WayfireSettingsState) {
    let snapshot = &state.snapshot;
    let workspace_detail = snapshot.workspace_switch_speed.detail();
    let workspace_label = snapshot.workspace_switch_speed.label();
    let lines = vec![
        section_header("Appearance"),
        toggle_row(
            ControlRow::toggle(
                "Window animations",
                snapshot.window_animations.label(),
                state.selected_row == 0,
            )
            .with_detail(state.animation_action_label()),
        ),
        toggle_row(
            ControlRow::toggle(
                "Wobbly windows",
                snapshot.wobbly_windows.label(),
                state.selected_row == 1,
            )
            .with_detail(state.wobbly_action_label()),
        ),
        section_gap(),
        section_header("Workspaces"),
        preset_row(ControlRow::preset(
            "Workspace switch speed",
            workspace_label,
            workspace_detail,
            state.selected_row == 2,
        )),
        toggle_row(
            ControlRow::toggle(
                "Workspace wraparound",
                snapshot.workspace_wraparound.label(),
                state.selected_row == 3,
            )
            .with_detail(state.workspace_wraparound_action_label()),
        ),
        toggle_row(
            ControlRow::toggle(
                "Cube workspace effect (Experimental)",
                snapshot.cube_workspaces.label(),
                state.selected_row == 4,
            )
            .with_detail(state.cube_action_label()),
        ),
        section_gap(),
        section_header("Startup"),
        read_only_row(ControlRow::read_only(
            "Waybar starts with desktop",
            snapshot.waybar_autostart.label(),
            state.selected_row == 5,
        )),
        read_only_row(ControlRow::read_only(
            "Background starts with desktop",
            snapshot.background_autostart.label(),
            state.selected_row == 6,
        )),
        read_only_row(ControlRow::read_only(
            "Notifications start with desktop",
            snapshot.notification_autostart.label(),
            state.selected_row == 7,
        )),
    ];
    let scroll = control_scroll_offset(area, state.selected_row);
    frame.render_widget(
        Paragraph::new(lines)
            .block(shell_panel_block(" Controls "))
            .scroll((scroll, 0)),
        area,
    );
}

fn control_scroll_offset(area: Rect, selected_row: usize) -> u16 {
    let selected_line: usize = match selected_row {
        0 => 1,
        1 => 2,
        2 => 5,
        3 => 6,
        4 => 7,
        5 => 10,
        6 => 11,
        7 => 12,
        _ => 0,
    };
    scroll_offset(selected_line, area.height)
}

fn render_animation_confirm(frame: &mut Frame<'_>, area: Rect, state: &WayfireSettingsState) {
    let WayfireSettingsDialog::ConfirmAnimations {
        target_enabled,
        preview,
    } = &state.dialog
    else {
        return;
    };

    let target = if *target_enabled { "On" } else { "Off" };
    let mut safety = vec!["Backup first.".to_string(), "No live reload.".to_string()];
    if preview.will_add_plugin {
        safety.push("Also adds animate to [core] plugins.".to_string());
    }
    safety.push("Restart/relogin may be needed.".to_string());

    render_confirmation_modal(
        frame,
        area,
        ConfirmModal {
            title: " Confirm ".to_string(),
            action: "Confirm Window animations".to_string(),
            change: vec![format!("Window animations -> {target}")],
            aios_will_change: vec!["[animate] enabled".to_string()],
            safety,
            controls: "Enter apply. Esc cancel.".to_string(),
        },
    );
}

fn render_wobbly_confirm(frame: &mut Frame<'_>, area: Rect, state: &WayfireSettingsState) {
    let WayfireSettingsDialog::ConfirmWobbly { target_enabled, .. } = &state.dialog else {
        return;
    };

    let target = if *target_enabled { "On" } else { "Off" };
    let plugin_action = if *target_enabled {
        "add wobbly"
    } else {
        "remove wobbly"
    };
    render_confirmation_modal(
        frame,
        area,
        ConfirmModal {
            title: " Confirm ".to_string(),
            action: "Confirm Wobbly windows".to_string(),
            change: vec![format!("Wobbly windows -> {target}")],
            aios_will_change: vec![format!("[core] plugins: {plugin_action}")],
            safety: vec![
                "Backup first.".to_string(),
                "No live reload.".to_string(),
                "Restart/relogin may be needed.".to_string(),
            ],
            controls: "Enter apply. Esc cancel.".to_string(),
        },
    );
}

fn render_workspace_speed_confirm(frame: &mut Frame<'_>, area: Rect, state: &WayfireSettingsState) {
    let WayfireSettingsDialog::ConfirmWorkspaceSpeed { target_preset, .. } = &state.dialog else {
        return;
    };

    let mut change = vec![format!(
        "Workspace switch speed -> {} ({} ms)",
        target_preset.label(),
        target_preset.duration_ms()
    )];
    change.extend(speed_slider_lines(*target_preset, area.width));
    render_confirmation_modal(
        frame,
        area,
        ConfirmModal {
            title: " Confirm ".to_string(),
            action: "Confirm Workspace switch speed".to_string(),
            change,
            aios_will_change: vec!["[vswitch] duration".to_string()],
            safety: vec![
                "Backup first.".to_string(),
                "No live reload.".to_string(),
                "Restart/relogin may be needed.".to_string(),
            ],
            controls: "Arrows choose. Enter apply. Esc.".to_string(),
        },
    );
}

fn render_workspace_wraparound_confirm(
    frame: &mut Frame<'_>,
    area: Rect,
    state: &WayfireSettingsState,
) {
    let WayfireSettingsDialog::ConfirmWorkspaceWraparound { target_enabled, .. } = &state.dialog
    else {
        return;
    };

    let target = if *target_enabled { "On" } else { "Off" };
    render_confirmation_modal(
        frame,
        area,
        ConfirmModal {
            title: " Confirm ".to_string(),
            action: "Confirm Workspace wraparound".to_string(),
            change: vec![format!("Workspace wraparound -> {target}")],
            aios_will_change: vec!["[vswitch] wraparound".to_string()],
            safety: vec![
                "Backup first.".to_string(),
                "No live reload.".to_string(),
                "Restart/relogin may be needed.".to_string(),
            ],
            controls: "Enter apply. Esc cancel.".to_string(),
        },
    );
}

fn render_cube_confirm(frame: &mut Frame<'_>, area: Rect, state: &WayfireSettingsState) {
    let WayfireSettingsDialog::ConfirmCube { target_enabled, .. } = &state.dialog else {
        return;
    };

    let target = if *target_enabled { "On" } else { "Off" };
    let plugin_action = if *target_enabled {
        "add cube"
    } else {
        "remove cube"
    };
    render_confirmation_modal(
        frame,
        area,
        ConfirmModal {
            title: " Confirm ".to_string(),
            action: "Confirm Cube workspace effect (Experimental)".to_string(),
            change: vec![format!("Cube workspace effect -> {target}")],
            aios_will_change: vec![format!("[core] plugins: {plugin_action}")],
            safety: vec![
                "Backup first.".to_string(),
                "Experimental: verify graphics behavior after changes.".to_string(),
                "Cube setup/options stay unchanged.".to_string(),
                "No live reload.".to_string(),
                "Restart/relogin may be needed.".to_string(),
            ],
            controls: "Enter apply. Esc cancel.".to_string(),
        },
    );
}

fn speed_slider_lines(selected: WorkspaceSpeedPreset, width: u16) -> Vec<String> {
    let presets = [
        WorkspaceSpeedPreset::Fast,
        WorkspaceSpeedPreset::Balanced,
        WorkspaceSpeedPreset::Smooth,
    ];
    let selected = presets
        .iter()
        .position(|preset| *preset == selected)
        .unwrap_or(0);
    let slider = SteppedSlider {
        steps: presets
            .iter()
            .map(|preset| SliderStep::new(preset.label(), format!("{} ms", preset.duration_ms())))
            .collect(),
        selected,
    };
    stepped_slider_bar(&slider, width < 96)
}
