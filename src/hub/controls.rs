#![allow(dead_code)]
//! Small rendering primitives for AIOS Hub control surfaces.
//!
//! These helpers own visual convention only. Feature state still owns row
//! meaning, selection, validation, and actions.

use ratatui::{
    text::{Line, Span},
    Frame,
};

use crate::hub::{
    modal_view::{centered_rect, render_modal_paragraph},
    shell::{
        accent_bold_style, active_item_style, dim_text_style, muted_text_style, primary_text_style,
        selected_item_style, warning_bold_style,
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlRowKind {
    Toggle,
    Preset,
    Slider,
    ReadOnly,
    Action,
    Danger,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlRow {
    pub kind: ControlRowKind,
    pub label: String,
    pub value: Option<String>,
    pub detail: Option<String>,
    pub selected: bool,
    pub disabled: bool,
}

impl ControlRow {
    pub fn toggle(label: impl Into<String>, value: impl Into<String>, selected: bool) -> Self {
        Self {
            kind: ControlRowKind::Toggle,
            label: label.into(),
            value: Some(value.into()),
            detail: None,
            selected,
            disabled: false,
        }
    }

    pub fn preset(
        label: impl Into<String>,
        value: impl Into<String>,
        detail: impl Into<String>,
        selected: bool,
    ) -> Self {
        Self {
            kind: ControlRowKind::Preset,
            label: label.into(),
            value: Some(value.into()),
            detail: Some(detail.into()),
            selected,
            disabled: false,
        }
    }

    pub fn read_only(label: impl Into<String>, value: impl Into<String>, selected: bool) -> Self {
        Self {
            kind: ControlRowKind::ReadOnly,
            label: label.into(),
            value: Some(value.into()),
            detail: Some("read-only".to_string()),
            selected,
            disabled: false,
        }
    }

    pub fn action(label: impl Into<String>, detail: impl Into<String>, selected: bool) -> Self {
        Self {
            kind: ControlRowKind::Action,
            label: label.into(),
            value: None,
            detail: Some(detail.into()),
            selected,
            disabled: false,
        }
    }

    pub fn danger(label: impl Into<String>, detail: impl Into<String>, selected: bool) -> Self {
        Self {
            kind: ControlRowKind::Danger,
            label: label.into(),
            value: None,
            detail: Some(detail.into()),
            selected,
            disabled: false,
        }
    }

    pub fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SliderStep {
    pub label: String,
    pub detail: String,
}

impl SliderStep {
    pub fn new(label: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            detail: detail.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteppedSlider {
    pub steps: Vec<SliderStep>,
    pub selected: usize,
}

pub struct ConfirmModal {
    pub title: String,
    pub action: String,
    pub change: Vec<String>,
    pub aios_will_change: Vec<String>,
    pub safety: Vec<String>,
    pub controls: String,
}

pub fn section_header(label: impl Into<String>) -> Line<'static> {
    Line::from(vec![
        Span::styled("  ", muted_text_style()),
        Span::styled(label.into(), accent_bold_style()),
    ])
}

pub fn section_gap() -> Line<'static> {
    Line::from("")
}

pub fn toggle_row(row: ControlRow) -> Line<'static> {
    render_row(row)
}

pub fn preset_row(row: ControlRow) -> Line<'static> {
    render_row(row)
}

pub fn slider_row(row: ControlRow) -> Line<'static> {
    render_row(row)
}

pub fn read_only_row(row: ControlRow) -> Line<'static> {
    render_row(row)
}

pub fn action_row(row: ControlRow) -> Line<'static> {
    render_row(row)
}

pub fn danger_row(row: ControlRow) -> Line<'static> {
    render_row(row)
}

pub fn stepped_slider(slider: &SteppedSlider) -> String {
    slider
        .steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let label = format!("{} {}", step.label, step.detail);
            if index == slider.selected {
                format!("[ {label} ]")
            } else {
                label
            }
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

pub fn stepped_slider_vertical(slider: &SteppedSlider) -> Vec<String> {
    slider
        .steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let marker = if index == slider.selected { ">" } else { " " };
            format!("{marker} {:<10} {}", step.label, step.detail)
        })
        .collect()
}

pub fn stepped_slider_bar(slider: &SteppedSlider, compact: bool) -> Vec<String> {
    if slider.steps.is_empty() {
        return vec!["Selected: Unknown".to_string()];
    }

    let selected = slider.selected.min(slider.steps.len().saturating_sub(1));
    let selected_step = &slider.steps[selected];
    let selected_label = format!("{} {}", selected_step.label, selected_step.detail);

    if compact {
        let first = slider
            .steps
            .first()
            .map(|step| format!("{} {}", step.label, step.detail))
            .unwrap_or_else(|| "Fast 150 ms".to_string());
        let last = slider
            .steps
            .last()
            .map(|step| format!("{} {}", step.label, step.detail))
            .unwrap_or_else(|| "Smooth 500 ms".to_string());
        return vec![
            format!("{first}  [{}]  {last}", slider_track(selected, 11)),
            format!("Selected: {selected_label}"),
        ];
    }

    let labels = slider
        .steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            let label = format!("{} {}", step.label, step.detail);
            if index == selected {
                format!("[{label}]")
            } else {
                label
            }
        })
        .collect::<Vec<_>>()
        .join("     ");

    vec![
        labels,
        format!("          [{}]", slider_track(selected, 15)),
        format!("Selected: {selected_label}"),
    ]
}

fn slider_track(selected: usize, width: usize) -> String {
    let width = width.max(5);
    let positions = [1usize, width / 2, width.saturating_sub(2)];
    let knob = positions
        .get(selected.min(positions.len().saturating_sub(1)))
        .copied()
        .unwrap_or(width / 2);
    (0..width)
        .map(|index| if index == knob { '●' } else { '─' })
        .collect()
}

pub fn scroll_offset(selected_line: usize, visible_height: u16) -> u16 {
    let visible_lines = visible_height.saturating_sub(2).max(1) as usize;
    selected_line.saturating_sub(visible_lines.saturating_sub(1)) as u16
}

pub fn render_confirmation_modal(
    frame: &mut Frame<'_>,
    area: ratatui::layout::Rect,
    modal: ConfirmModal,
) {
    let popup = centered_rect(96, 96, area);
    let mut lines = vec![label_value_line("Action", modal.action)];

    extend_compact_section(&mut lines, "Change", modal.change);
    extend_compact_section(&mut lines, "AIOS will change", modal.aios_will_change);
    extend_compact_section(&mut lines, "Safety", modal.safety);
    lines.push(label_value_line("Controls", modal.controls));

    render_modal_paragraph(frame, popup, &modal.title, lines);
}

fn extend_compact_section(
    lines: &mut Vec<Line<'static>>,
    label: &'static str,
    values: Vec<String>,
) {
    let mut values = values.into_iter();
    if let Some(first) = values.next() {
        lines.push(label_value_line(label, first));
        lines.extend(values.map(|value| Line::from(format!("  {value}"))));
    } else {
        lines.push(label_value_line(label, "-".to_string()));
    }
}

fn label_value_line(label: &'static str, value: String) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{label}: "), accent_bold_style()),
        Span::styled(value, muted_text_style()),
    ])
}

fn render_row(row: ControlRow) -> Line<'static> {
    let is_read_only = row.kind == ControlRowKind::ReadOnly;
    let marker = if row.disabled {
        "x "
    } else if is_read_only && row.selected {
        ". "
    } else if is_read_only {
        "- "
    } else if row.selected {
        "> "
    } else {
        "  "
    };
    let marker_style = if row.disabled || is_read_only {
        muted_text_style()
    } else if row.kind == ControlRowKind::Danger {
        warning_bold_style()
    } else if row.selected {
        selected_item_style()
    } else {
        muted_text_style()
    };
    let label_style = if row.disabled || is_read_only {
        muted_text_style()
    } else if row.kind == ControlRowKind::Danger {
        warning_bold_style()
    } else if row.selected {
        selected_item_style()
    } else {
        primary_text_style()
    };
    let value_style = if row.disabled {
        dim_text_style()
    } else if is_read_only {
        muted_text_style()
    } else if row.kind == ControlRowKind::Danger {
        warning_bold_style()
    } else if row.selected {
        selected_item_style()
    } else {
        active_item_style()
    };
    let detail_style = if row.disabled {
        dim_text_style()
    } else if is_read_only {
        muted_text_style()
    } else if row.kind == ControlRowKind::Danger {
        warning_bold_style()
    } else {
        active_item_style()
    };

    let mut spans = vec![
        Span::styled(marker, marker_style),
        Span::styled(format!("{:<28}", row.label), label_style),
    ];
    if let Some(value) = row.value {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(value, value_style));
    }
    if let Some(detail) = row.detail {
        spans.push(Span::styled("  ", muted_text_style()));
        spans.push(Span::styled(detail, detail_style));
    }
    Line::from(spans)
}
