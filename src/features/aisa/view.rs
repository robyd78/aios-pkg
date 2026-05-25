use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use crate::{
    features::aisa::state::{AisaMessageRole, AisaState},
    hub::shell::{
        accent_bold_style, active_item_style, dim_text_style, info_block, muted_text_style,
        primary_text_style, shell_panel_block, shell_panel_block_with_border, success_bold_style,
        warning_bold_style,
    },
    services::aisa_provider::AisaProviderStatus,
};

const ASSISTANT_ACCENT: Color = Color::Rgb(196, 150, 255);

#[derive(Debug, Clone, PartialEq, Eq)]
struct RenderedLine {
    text: String,
    style: Style,
}

pub fn render(frame: &mut Frame<'_>, area: Rect, aisa: &AisaState) {
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(6),
            Constraint::Min(5),
            Constraint::Length(5),
        ])
        .split(area);

    render_header(frame, layout[0], aisa);
    render_chat(frame, layout[1], aisa);
    render_input(frame, layout[2], aisa);
}

fn render_header(frame: &mut Frame<'_>, area: Rect, aisa: &AisaState) {
    let lines = vec![
        Line::from(Span::styled(" Aisa", accent_bold_style())),
        Line::from(vec![
            Span::raw("Full chat workspace. Panel stays your quick companion.  "),
            provider_badge(&aisa.provider_status),
        ]),
        Line::from(vec![
            Span::styled("Mode: ", muted_text_style()),
            Span::styled(aisa.model_mode_label(), assistant_style()),
            Span::styled("   Model: ", muted_text_style()),
            Span::styled(aisa.model_display_label(), primary_text_style()),
        ]),
        Line::from(Span::styled(
            aisa.runtime_indicator_label(),
            muted_text_style(),
        )),
    ];
    frame.render_widget(
        Paragraph::new(lines).block(info_block(" AI Assistant ")),
        area,
    );
}

fn render_chat(frame: &mut Frame<'_>, area: Rect, aisa: &AisaState) {
    let content_width = usize::from(area.width.saturating_sub(4)).max(1);
    let mut rendered_lines = flatten_conversation_lines(aisa, content_width);

    if rendered_lines.is_empty() {
        rendered_lines.push(RenderedLine {
            text: "Aisa is waiting for the first message.".to_string(),
            style: muted_text_style(),
        });
    }
    if matches!(aisa.provider_status, AisaProviderStatus::NotConfigured) {
        rendered_lines.push(RenderedLine {
            text: String::new(),
            style: Style::default(),
        });
        rendered_lines.extend(wrap_text(
            "Config hint: create ~/.config/aios/aisa.toml with provider, base_url, standard_model, deep_think_model, and default_mode.",
            content_width,
            muted_text_style(),
        ));
    }

    let inner_height = usize::from(area.height.saturating_sub(2));
    let show_indicator = aisa.is_viewing_history();
    let viewport_height = if show_indicator {
        inner_height.saturating_sub(1)
    } else {
        inner_height
    };
    let visible_range = aisa.conversation_visible_range(rendered_lines.len(), viewport_height);
    let mut lines: Vec<Line<'static>> = rendered_lines[visible_range]
        .iter()
        .map(|line| Line::from(Span::styled(line.text.clone(), line.style)))
        .collect();

    if show_indicator {
        lines.push(Line::from(Span::styled(
            "Viewing history - End jumps to latest",
            muted_text_style(),
        )));
    }

    frame.render_widget(
        Paragraph::new(lines).block(shell_panel_block_with_border(" Conversation ", Color::Cyan)),
        area,
    );
}

fn flatten_conversation_lines(aisa: &AisaState, content_width: usize) -> Vec<RenderedLine> {
    let mut lines = Vec::new();
    for (index, message) in aisa.messages.iter().enumerate() {
        if index > 0 {
            lines.push(RenderedLine {
                text: String::new(),
                style: Style::default(),
            });
        }
        lines.push(RenderedLine {
            text: message.role.label().to_string(),
            style: role_style(message.role),
        });
        for line in message.text.lines() {
            lines.extend(wrap_text(
                &format!("  {line}"),
                content_width,
                Style::default(),
            ));
        }
    }
    lines
}

fn wrap_text(text: &str, width: usize, style: Style) -> Vec<RenderedLine> {
    let width = width.max(1);
    if text.is_empty() {
        return vec![RenderedLine {
            text: String::new(),
            style,
        }];
    }

    let mut lines = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if current.chars().count() >= width {
            lines.push(RenderedLine {
                text: current,
                style,
            });
            current = String::new();
        }
        current.push(ch);
    }

    if !current.is_empty() || lines.is_empty() {
        lines.push(RenderedLine {
            text: current,
            style,
        });
    }
    lines
}

fn render_input(frame: &mut Frame<'_>, area: Rect, aisa: &AisaState) {
    let preview_lines = input_preview_lines(aisa, usize::from(area.width.saturating_sub(4)).max(1));
    let mut lines = Vec::new();
    for (index, preview) in preview_lines.into_iter().enumerate() {
        let prefix = if index == 0 { "> " } else { "  " };
        let style = if aisa.input.is_empty() {
            dim_text_style()
        } else {
            primary_text_style()
        };
        lines.push(Line::from(vec![
            Span::styled(prefix, active_item_style()),
            Span::styled(preview, style),
            Span::styled(" ", primary_text_style()),
        ]));
    }

    let helper = if aisa.status == "Input limit reached." {
        if let Some(stats) = aisa.input_stats_label() {
            format!("Input limit reached | {stats}")
        } else {
            "Input limit reached".to_string()
        }
    } else if let Some(helper) = aisa.input_helper_label() {
        helper
    } else {
        aisa.status.clone()
    };
    lines.push(Line::from(Span::styled(
        format!("{helper}  |  Enter send | F6 model | Esc back | Ctrl+C quit"),
        muted_text_style(),
    )));

    frame.render_widget(
        Paragraph::new(lines).block(shell_panel_block(" Prompt ")),
        area,
    );
}

fn input_preview_lines(aisa: &AisaState, content_width: usize) -> Vec<String> {
    if aisa.input.is_empty() {
        return vec![aisa.input_placeholder().to_string()];
    }

    let raw_lines: Vec<&str> = aisa.input.lines().collect();
    let start = raw_lines.len().saturating_sub(2);
    let mut preview = Vec::new();
    for line in raw_lines.iter().skip(start) {
        let wrapped = wrap_text(line, content_width, Style::default());
        if wrapped.is_empty() {
            preview.push(String::new());
        } else {
            preview.push(wrapped[0].text.clone());
        }
    }
    if raw_lines.len() > 2 {
        preview.insert(0, "...".to_string());
    }
    preview.truncate(2);
    preview
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::aisa::state::AisaMessageRole;

    #[test]
    fn conversation_flattening_wraps_long_message_lines() {
        let mut state = AisaState::default();
        state.messages.clear();
        state.append_message(
            AisaMessageRole::Assistant,
            "This is a longer answer that should wrap across several display lines.",
        );

        let lines = flatten_conversation_lines(&state, 20);

        assert!(lines.len() > 3);
        assert!(lines.iter().all(|line| line.text.chars().count() <= 20));
    }

    #[test]
    fn conversation_flattening_preserves_multiline_message_indentation() {
        let mut state = AisaState::default();
        state.messages.clear();
        state.append_message(
            AisaMessageRole::User,
            "fn main() {\n    println!(\"hi\");\n}",
        );

        let lines = flatten_conversation_lines(&state, 40);

        assert!(lines.iter().any(|line| line.text.contains("    println!")));
    }

    #[test]
    fn input_preview_handles_multiline_input() {
        let mut state = AisaState::default();
        state.handle_paste_text("one\ntwo\n    three");

        let lines = input_preview_lines(&state, 20);

        assert!(lines.iter().any(|line| line.contains("...")));
        assert!(lines.iter().any(|line| line.contains("two")));
    }
}

fn role_style(role: AisaMessageRole) -> Style {
    match role {
        AisaMessageRole::System => muted_text_style().add_modifier(Modifier::BOLD),
        AisaMessageRole::User => accent_bold_style(),
        AisaMessageRole::Assistant => assistant_style(),
    }
}

fn provider_badge(status: &AisaProviderStatus) -> Span<'static> {
    let label = format!("Provider: {}", status.label());
    match status {
        AisaProviderStatus::NotConfigured => Span::styled(label, warning_bold_style()),
        AisaProviderStatus::Offline => Span::styled(label, dim_text_style()),
        AisaProviderStatus::Ready => Span::styled(label, success_bold_style()),
        AisaProviderStatus::Generating => Span::styled(label, assistant_style()),
        AisaProviderStatus::Error(_) => Span::styled(
            label,
            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
        ),
    }
}

fn assistant_style() -> Style {
    Style::default()
        .fg(ASSISTANT_ACCENT)
        .add_modifier(Modifier::BOLD)
}
