use ratatui::{
    style::Color,
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use crate::{
    features::shortcuts::state::{IntentRow, RankedCandidate, ShortcutsDialog, ShortcutsState},
    hub::{
        modal_view::{centered_rect, render_modal_paragraph},
        shell::{
            accent_bold_style, active_item_style, info_block, muted_text_style,
            selected_item_style, shell_panel_block, shell_panel_block_with_border,
            warning_bold_style,
        },
    },
};

pub fn render(frame: &mut Frame<'_>, area: ratatui::layout::Rect, shortcuts: &ShortcutsState) {
    let layout = ratatui::layout::Layout::default()
        .direction(ratatui::layout::Direction::Vertical)
        .constraints([
            ratatui::layout::Constraint::Length(6),
            ratatui::layout::Constraint::Min(10),
            ratatui::layout::Constraint::Length(4),
        ])
        .split(area);

    let hero = vec![
        Line::from(Span::styled(" App Shortcuts", accent_bold_style())),
        Line::from(""),
        Line::from("Choose which app owns each role before any keyboard shortcut is applied."),
        Line::from(Span::styled(shortcuts.status.clone(), active_item_style())),
        Line::from(Span::styled(
            shortcuts.discovery_state_label(),
            muted_text_style(),
        )),
        Line::from(Span::styled(
            "Preferred-app selection is live. Wayfire preview is read-only and does not write config.",
            muted_text_style(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(hero).block(info_block(" Intent Launcher ")),
        layout[0],
    );

    render_intent_list(
        frame,
        layout[1],
        &shortcuts.rows(),
        shortcuts.selected_intent,
    );

    let footer = vec![
        Line::from(Span::styled(
            shortcuts.selected_label(),
            selected_item_style(),
        )),
        Line::from(Span::styled(
            format!(
                "Preferred apps are user-owned choices. Last refresh: {}",
                shortcuts.last_refresh_label()
            ),
            muted_text_style(),
        )),
        Line::from(Span::styled(shortcuts.phase_note(), muted_text_style())),
    ];
    frame.render_widget(
        Paragraph::new(footer).block(shell_panel_block(" Status ")),
        layout[2],
    );

    render_picker_overlay(frame, area, shortcuts);
    render_apply_overlay(frame, area, shortcuts);
}

fn render_intent_list(
    frame: &mut Frame<'_>,
    area: ratatui::layout::Rect,
    rows: &[IntentRow],
    selected_index: usize,
) {
    let mut lines = Vec::new();

    for (index, row) in rows.iter().enumerate() {
        let selected = index == selected_index;
        let title = format!("{} {}", if selected { ">" } else { " " }, row.intent.label);
        let preferred_style = if row.preferred_missing {
            warning_bold_style()
        } else if selected {
            selected_item_style()
        } else {
            active_item_style()
        };

        lines.push(Line::from(Span::styled(
            title,
            if selected {
                selected_item_style()
            } else {
                active_item_style()
            },
        )));
        lines.push(Line::from(Span::styled(
            row.intent.description,
            muted_text_style(),
        )));
        lines.push(Line::from(vec![
            Span::styled(
                format!("Shortcut: {}   ", row.intent.default_shortcut),
                muted_text_style(),
            ),
            Span::raw("Preferred app: "),
            Span::styled(row.preferred_label.clone(), preferred_style),
        ]));
        lines.push(Line::from(Span::styled(
            format!("Candidates: {} available", row.candidate_count),
            muted_text_style(),
        )));
        lines.push(Line::from(vec![
            Span::styled("Binding preview: ", muted_text_style()),
            Span::styled(
                row.binding_status_label.clone(),
                if row.binding_status_warning {
                    warning_bold_style()
                } else if selected {
                    selected_item_style()
                } else {
                    active_item_style()
                },
            ),
        ]));

        if index + 1 < rows.len() {
            lines.push(Line::from(""));
        }
    }

    let block = shell_panel_block_with_border(" Ownership ", Color::Cyan);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn render_picker_overlay(
    frame: &mut Frame<'_>,
    area: ratatui::layout::Rect,
    shortcuts: &ShortcutsState,
) {
    if !matches!(&shortcuts.dialog, ShortcutsDialog::CandidatePicker { .. }) {
        return;
    }

    let popup = centered_rect(74, 66, area);
    let candidates = shortcuts.picker_candidates();
    let mut lines = Vec::new();
    let Some(intent) = shortcuts.picker_intent_definition() else {
        return;
    };

    lines.push(Line::from(Span::styled(
        shortcuts.picker_title(),
        accent_bold_style(),
    )));
    lines.push(Line::from(intent.description));
    lines.push(Line::from(""));
    lines.push(Line::from(format!(
        "Filter: {}",
        if shortcuts.picker_filter.is_empty() {
            "<type to filter>".to_string()
        } else {
            shortcuts.picker_filter.clone()
        }
    )));

    if let Some(message) = &shortcuts.picker_message {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            message.clone(),
            selected_item_style(),
        )));
    }

    lines.push(Line::from(""));
    if shortcuts.picker_is_loading() {
        lines.push(Line::from(Span::styled(
            "Loading available apps...",
            muted_text_style(),
        )));
        lines.push(Line::from(Span::styled(
            "The candidate list will update when discovery finishes.",
            muted_text_style(),
        )));
    } else if candidates.is_empty() && shortcuts.picker_has_valid_empty_result() {
        lines.push(Line::from(Span::styled(
            "No app candidates match the current filter.",
            muted_text_style(),
        )));
    } else if candidates.is_empty() {
        lines.push(Line::from(Span::styled(
            "App discovery has not finished yet.",
            muted_text_style(),
        )));
    } else {
        let visible_limit = 10usize;
        let selected = shortcuts
            .picker_selected
            .min(candidates.len().saturating_sub(1));
        let half_window = visible_limit / 2;
        let start = selected.saturating_sub(half_window);
        let end = (start + visible_limit).min(candidates.len());

        for (offset, candidate) in candidates[start..end].iter().enumerate() {
            let index = start + offset;
            render_candidate_lines(&mut lines, candidate, index == selected);
        }

        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("Showing {}-{} of {}", start + 1, end, candidates.len()),
            muted_text_style(),
        )));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Enter saves this preferred app. Esc closes without changes.",
        muted_text_style(),
    )));
    lines.push(Line::from(Span::styled(
        "Bindings are still read-only. Compositor integration comes later.",
        muted_text_style(),
    )));

    render_modal_paragraph(frame, popup, " App Picker ", lines);
}

fn render_apply_overlay(
    frame: &mut Frame<'_>,
    area: ratatui::layout::Rect,
    shortcuts: &ShortcutsState,
) {
    if !matches!(&shortcuts.dialog, ShortcutsDialog::ApplyConfirm { .. }) {
        return;
    }

    let popup = centered_rect(84, 92, area);
    let mut lines = vec![
        Line::from(Span::styled(
            "Apply AIOS-managed Wayfire shortcuts",
            accent_bold_style(),
        )),
        Line::from(Span::styled(
            "Writes only: binding_aios_* / command_aios_*",
            selected_item_style(),
        )),
        Line::from("User shortcuts stay untouched. No live reload."),
        Line::from("Restart Wayfire or log out/in after apply."),
    ];

    for binding in shortcuts.planned_binding_lines() {
        lines.push(Line::from(format!("{binding}")));
    }

    lines.push(Line::from(Span::styled(
        "Backup will be created beside wayfire.ini.",
        muted_text_style(),
    )));
    lines.push(Line::from(Span::styled(
        "Enter writes AIOS keys. Esc cancels without changes.",
        muted_text_style(),
    )));

    render_modal_paragraph(frame, popup, " Apply Shortcuts ", lines);
}

fn render_candidate_lines(
    lines: &mut Vec<Line<'static>>,
    candidate: &RankedCandidate,
    selected: bool,
) {
    let prefix = if selected { "> " } else { "  " };
    lines.push(Line::from(if selected {
        Span::styled(format!("{prefix}{}", candidate.name), selected_item_style())
    } else {
        Span::raw(format!("{prefix}{}", candidate.name))
    }));
    lines.push(Line::from(Span::styled(
        format!(
            "   {} confidence via {}",
            candidate.confidence, candidate.reason,
        ),
        muted_text_style(),
    )));
    lines.push(Line::from(Span::styled(
        format!("   {}", candidate.identity_label),
        muted_text_style(),
    )));
}
