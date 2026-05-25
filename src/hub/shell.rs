//! Hub shell state and responsibilities.
//!
//! The current shell behavior still largely lives in `src/ui.rs`, but this file
//! now owns the first minimal shell state boundary for future extraction.

use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

use crate::{
    app::{App, InputMode},
    hub::router::TopTab,
};

/// High-level shell responsibilities for AIOS Hub.
///
/// Retained as shell-boundary vocabulary while extraction continues.
#[allow(dead_code)]
pub const SHELL_SCOPE: &[&str] = &[
    "layout",
    "top-level navigation",
    "top search",
    "modal presentation",
    "global notifications",
    "app lifecycle",
];

/// Minimal shell-owned state.
///
/// This intentionally starts with top-level route ownership only. Feature state
/// remains in `App` until later extractions are justified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubModule {
    Installer,
    DisplayTool,
    UsbTool,
    Settings,
    Aisa,
    Shortcuts,
    WayfireSettings,
    Repair,
    Theme,
    Exit,
}

impl HubModule {
    pub const ALL: [Self; 10] = [
        Self::Settings,
        Self::Aisa,
        Self::Installer,
        Self::DisplayTool,
        Self::UsbTool,
        Self::Shortcuts,
        Self::WayfireSettings,
        Self::Repair,
        Self::Theme,
        Self::Exit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Installer => "Package Manager",
            Self::DisplayTool => "Display Tool",
            Self::UsbTool => "AIOS USB",
            Self::Settings => "Settings",
            Self::Aisa => "Aisa",
            Self::Shortcuts => "Shortcuts",
            Self::WayfireSettings => "Wayfire Settings",
            Self::Repair => "Repair",
            Self::Theme => "Theme",
            Self::Exit => "Exit",
        }
    }

    pub fn available(self) -> bool {
        matches!(
            self,
            Self::Installer
                | Self::UsbTool
                | Self::Settings
                | Self::Aisa
                | Self::Shortcuts
                | Self::WayfireSettings
                | Self::Exit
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellFocus {
    Hub,
    Tool,
    Ai,
}

impl ShellFocus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Hub => "HUB",
            Self::Tool => "TOOL",
            Self::Ai => "AI",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellState {
    pub current_tab: TopTab,
    pub done_return_tab: Option<TopTab>,
    pub ai_panel_open: bool,
    pub sidebar_visible: bool,
    pub focus: ShellFocus,
    pub active_module: HubModule,
    pub selected_module: HubModule,
}

impl Default for ShellState {
    fn default() -> Self {
        Self {
            current_tab: TopTab::Install,
            done_return_tab: None,
            ai_panel_open: false,
            sidebar_visible: true,
            focus: ShellFocus::Hub,
            active_module: HubModule::Settings,
            selected_module: HubModule::Settings,
        }
    }
}

impl ShellState {
    pub fn toggle_ai_panel(&mut self) {
        self.ai_panel_open = !self.ai_panel_open;
        if !self.ai_panel_open && self.focus == ShellFocus::Ai {
            self.focus = ShellFocus::Hub;
        }
    }

    pub fn select_next_module(&mut self) {
        self.selected_module = self.selected_module.next();
    }

    pub fn select_prev_module(&mut self) {
        self.selected_module = self.selected_module.prev();
    }

    pub fn enter_selected_module(&mut self) -> bool {
        if self.selected_module.available() {
            self.active_module = self.selected_module;
            self.focus = ShellFocus::Tool;
            true
        } else {
            false
        }
    }

    pub fn return_to_hub(&mut self) {
        self.focus = ShellFocus::Hub;
        self.sidebar_visible = true;
        self.selected_module = self.active_module;
    }

    pub fn enter_ai(&mut self) -> bool {
        if self.ai_panel_open {
            self.focus = ShellFocus::Ai;
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleEntryResult {
    Entered(HubModule),
    Unavailable(HubModule),
    ExitRequested,
}

impl ModuleEntryResult {
    pub fn status_message(self) -> String {
        match self {
            Self::Entered(module) => format!("Entered {}.", module.label()),
            Self::Unavailable(module) => format!("{} is not implemented yet.", module.label()),
            Self::ExitRequested => "Exit selected.".to_string(),
        }
    }
}

pub fn enter_selected_module(app: &mut App) -> ModuleEntryResult {
    let selected = app.shell.selected_module;
    if selected == HubModule::Exit {
        app.shell.active_module = HubModule::Exit;
        app.shell.focus = ShellFocus::Tool;
        return ModuleEntryResult::ExitRequested;
    }
    if !app.shell.enter_selected_module() {
        return ModuleEntryResult::Unavailable(selected);
    }
    match selected {
        HubModule::Installer => {}
        HubModule::Settings => {
            app.settings.enter_module();
        }
        HubModule::Aisa => {
            app.aisa.enter_module();
        }
        HubModule::Shortcuts => {
            app.shortcuts.enter_module();
        }
        HubModule::WayfireSettings => {
            app.wayfire_settings.enter_module();
        }
        HubModule::UsbTool => {
            app.usb.enter_module();
        }
        HubModule::Exit => {}
        _ => {}
    }
    ModuleEntryResult::Entered(selected)
}

pub fn preview_selected_module(app: &mut App) {
    let selected = app.shell.selected_module;
    app.shell.active_module = selected;
    match selected {
        HubModule::Installer => {}
        HubModule::Settings => {
            app.settings.enter_module();
        }
        HubModule::Aisa => {
            app.aisa.enter_module();
        }
        HubModule::Shortcuts => {
            app.shortcuts.enter_module();
        }
        HubModule::WayfireSettings => {
            app.wayfire_settings.enter_module();
        }
        HubModule::UsbTool => {
            app.usb.enter_module();
        }
        HubModule::Exit => {}
        _ => {}
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ShellLayout {
    pub workspace: Rect,
}

const CYAN_ACCENT: Color = Color::Cyan;
const BORDER_DIM: Color = Color::DarkGray;
const PANEL_FILL: Color = Color::Rgb(8, 12, 16);
const TEXT_PRIMARY: Color = Color::White;
const TEXT_MUTED: Color = Color::Gray;
const TEXT_DIM: Color = Color::DarkGray;
const SUCCESS: Color = Color::Green;
const DANGER: Color = Color::Red;
const WARNING: Color = Color::Yellow;
const SIDEBAR_WIDTH: u16 = 28;
const AI_PANEL_WIDTH: u16 = 30;

pub fn shell_surface_style() -> Style {
    Style::default().bg(PANEL_FILL).fg(TEXT_PRIMARY)
}

pub fn shell_bordered_block(border_color: Color) -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border_color))
        .style(shell_surface_style())
}

pub fn shell_panel_block<'a>(title: &'a str) -> Block<'a> {
    shell_bordered_block(BORDER_DIM).title(title)
}

pub fn shell_panel_block_with_border<'a>(title: &'a str, border_color: Color) -> Block<'a> {
    shell_bordered_block(border_color).title(title)
}

pub fn modal_block<'a>(title: &'a str) -> Block<'a> {
    shell_panel_block_with_border(title, CYAN_ACCENT)
}

pub fn info_block<'a>(title: &'a str) -> Block<'a> {
    shell_panel_block_with_border(title, CYAN_ACCENT)
}

pub fn danger_block<'a>(title: &'a str) -> Block<'a> {
    shell_panel_block_with_border(title, DANGER)
}

pub fn success_style() -> Style {
    Style::default().fg(SUCCESS)
}

pub fn danger_style() -> Style {
    Style::default().fg(DANGER)
}

pub fn warning_style() -> Style {
    Style::default().fg(WARNING)
}

pub fn info_style() -> Style {
    Style::default().fg(CYAN_ACCENT)
}

pub fn success_bold_style() -> Style {
    success_style().add_modifier(Modifier::BOLD)
}

pub fn danger_bold_style() -> Style {
    danger_style().add_modifier(Modifier::BOLD)
}

pub fn warning_bold_style() -> Style {
    warning_style().add_modifier(Modifier::BOLD)
}

pub fn info_bold_style() -> Style {
    info_style().add_modifier(Modifier::BOLD)
}

pub fn primary_text_style() -> Style {
    Style::default().fg(TEXT_PRIMARY)
}

pub fn muted_text_style() -> Style {
    Style::default().fg(TEXT_MUTED)
}

pub fn dim_text_style() -> Style {
    Style::default().fg(TEXT_DIM)
}

pub fn accent_bold_style() -> Style {
    Style::default()
        .fg(CYAN_ACCENT)
        .add_modifier(Modifier::BOLD)
}

pub fn selected_item_style() -> Style {
    Style::default()
        .fg(Color::Black)
        .bg(CYAN_ACCENT)
        .add_modifier(Modifier::BOLD)
}

pub fn active_item_style() -> Style {
    Style::default()
        .fg(CYAN_ACCENT)
        .add_modifier(Modifier::BOLD)
}

pub fn inactive_item_style(available: bool) -> Style {
    Style::default().fg(if available { TEXT_MUTED } else { TEXT_DIM })
}

pub fn render_shell_frame(f: &mut Frame<'_>, app: &App, footer_hint: &str) -> ShellLayout {
    let root = f.area();
    let vertical = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(12),
            Constraint::Length(3),
        ])
        .split(root);

    let body = if app.shell.ai_panel_open {
        if app.shell.sidebar_visible {
            Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Length(SIDEBAR_WIDTH),
                    Constraint::Min(20),
                    Constraint::Length(AI_PANEL_WIDTH),
                ])
                .split(vertical[1])
        } else {
            Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Min(20), Constraint::Length(AI_PANEL_WIDTH)])
                .split(vertical[1])
        }
    } else {
        if app.shell.sidebar_visible {
            Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Length(SIDEBAR_WIDTH), Constraint::Min(20)])
                .split(vertical[1])
        } else {
            Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Min(20)])
                .split(vertical[1])
        }
    };

    let top_search = vertical[0];
    let (sidebar, content_shell, ai_panel) = if app.shell.sidebar_visible {
        let sidebar = body[0];
        let content_shell = body[1];
        let ai_panel = if app.shell.ai_panel_open {
            Some(body[2])
        } else {
            None
        };
        (Some(sidebar), content_shell, ai_panel)
    } else {
        let content_shell = body[0];
        let ai_panel = if app.shell.ai_panel_open {
            Some(body[1])
        } else {
            None
        };
        (None, content_shell, ai_panel)
    };
    let status_bar = vertical[2];

    f.render_widget(shell_bordered_block(BORDER_DIM), root);

    render_top_search(f, top_search, app);
    if let Some(sidebar) = sidebar {
        render_sidebar(f, sidebar, app);
    }
    render_status_bar(f, status_bar, app, footer_hint);

    if let Some(area) = ai_panel {
        render_ai_panel(f, area, app);
    }

    let content_inner = render_tool_shell(f, content_shell, app);

    ShellLayout {
        workspace: content_inner,
    }
}

fn render_top_search(f: &mut Frame<'_>, area: Rect, app: &App) {
    let search_label = if app.search_active {
        format!(" / {}", app.search_query)
    } else {
        " / search packages, commands later".to_string()
    };
    let mode_label = match app.input_mode {
        InputMode::Nav => "NAV",
        InputMode::Insert => "INSERT",
    };
    let focus_label = app.shell.focus.label();
    let ai_label = if app.shell.ai_panel_open {
        "AI panel: open"
    } else {
        "AI panel: hidden"
    };
    let line = Line::from(vec![
        Span::styled(" AIOS HUB ", accent_bold_style()),
        Span::raw("  "),
        Span::styled(search_label, primary_text_style()),
        Span::raw("  "),
        Span::styled("keyboard-first", muted_text_style()),
        Span::raw("  "),
        Span::styled(mode_label, warning_bold_style()),
        Span::raw("  "),
        Span::styled(focus_label, accent_bold_style()),
        Span::raw("  "),
        Span::styled(ai_label, muted_text_style()),
    ]);

    let widget = Paragraph::new(vec![line]).block(shell_panel_block(" Search "));
    f.render_widget(widget, area);
}

fn render_sidebar(f: &mut Frame<'_>, area: Rect, app: &App) {
    let mut lines = vec![Line::from(""), Line::from("  Hub Modules"), Line::from("")];
    for module in HubModule::ALL {
        lines.push(hub_module_line(app, module));
        lines.push(Line::from(""));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled("Controls", muted_bold_style())));
    lines.push(Line::from(" ↑↓ select module"));
    lines.push(Line::from(" →/Enter open module"));
    lines.push(Line::from(" ←/Esc back out"));
    lines.push(Line::from(" F2 toggle AI"));
    lines.push(Line::from(" F3 focus AI"));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled("Focus", muted_bold_style())));
    lines.push(Line::from(format!(" {} active", app.shell.focus.label())));

    let widget = Paragraph::new(lines).block(shell_panel_block_with_border(
        " Hub ",
        if app.shell.focus == ShellFocus::Hub {
            CYAN_ACCENT
        } else {
            BORDER_DIM
        },
    ));
    f.render_widget(widget, area);
}

fn render_tool_shell(f: &mut Frame<'_>, area: Rect, app: &App) -> Rect {
    let outer = shell_panel_block_with_border(
        "",
        if app.shell.focus == ShellFocus::Tool {
            CYAN_ACCENT
        } else {
            BORDER_DIM
        },
    )
    .title(Line::from(vec![
        Span::styled(
            format!(" {} ", app.shell.active_module.label()),
            accent_bold_style(),
        ),
        Span::raw(" "),
        Span::styled(
            active_module_subtitle(app.shell.active_module),
            muted_text_style(),
        ),
    ]));
    let inner = outer.inner(area);
    f.render_widget(outer, area);

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(5)])
        .split(inner);

    render_local_navigation(f, sections[0], app);
    sections[1]
}

fn render_status_bar(f: &mut Frame<'_>, area: Rect, app: &App, footer_hint: &str) {
    let line = Line::from(vec![
        Span::styled(" Status ", accent_bold_style()),
        Span::raw(" "),
        Span::styled(app.status.as_str(), primary_text_style()),
        Span::raw("  "),
        Span::styled("•", dim_text_style()),
        Span::raw("  "),
        Span::styled(footer_hint, muted_text_style()),
    ]);
    let widget = Paragraph::new(vec![line]).block(shell_panel_block(" Actions "));
    f.render_widget(widget, area);
}

fn render_ai_panel(f: &mut Frame<'_>, area: Rect, app: &App) {
    let lines = vec![
        Line::from(Span::styled("Aisa companion", accent_bold_style())),
        Line::from(""),
        Line::from("Context-aware help will live here."),
        Line::from("Quick companion surface across Hub."),
        Line::from(""),
        Line::from("Future:"),
        Line::from("• explain current screen"),
        Line::from("• suggest safe actions"),
        Line::from("• recent AI activity"),
    ];
    let widget = Paragraph::new(lines).block(shell_panel_block_with_border(
        " AI Panel ",
        if app.shell.focus == ShellFocus::Ai {
            CYAN_ACCENT
        } else {
            BORDER_DIM
        },
    ));
    f.render_widget(widget, area);
}

fn render_local_navigation(f: &mut Frame<'_>, area: Rect, app: &App) {
    match app.shell.active_module {
        HubModule::Installer => render_local_tabs(f, area, app),
        HubModule::Settings => render_settings_nav_strip(f, area),
        HubModule::Aisa => render_aisa_nav_strip(f, area),
        HubModule::Shortcuts => render_shortcuts_nav_strip(f, area),
        HubModule::WayfireSettings => render_wayfire_settings_nav_strip(f, area),
        HubModule::UsbTool => render_usb_nav_strip(f, area),
        HubModule::Exit => render_module_strip(f, area, "Exit AIOS Hub"),
        _ => render_module_strip(f, area, "No local tabs yet."),
    }
}

fn active_module_subtitle(module: HubModule) -> &'static str {
    match module {
        HubModule::Installer => "APT-managed application layer",
        HubModule::UsbTool => "bootable media writer",
        HubModule::Settings => "machine control center",
        HubModule::Aisa => "text-first AI assistant",
        HubModule::Shortcuts => "intent-based app launcher",
        HubModule::WayfireSettings => "desktop shell inspection",
        HubModule::Exit => "leave AIOS Hub",
        _ => "Hub module",
    }
}

fn hub_module_line(app: &App, module: HubModule) -> Line<'static> {
    let label = module.label();
    let padded = format!("  {label:<20}  ");
    if app.shell.selected_module == module && app.shell.focus == ShellFocus::Hub {
        Line::from(vec![Span::styled(padded, selected_item_style())])
    } else if app.shell.active_module == module {
        Line::from(vec![
            Span::styled("▌", accent_bold_style()),
            Span::raw(" "),
            Span::styled(format!("{label:<20}"), active_item_style()),
        ])
    } else {
        Line::from(vec![Span::styled(
            padded,
            inactive_item_style(module.available()),
        )])
    }
}

fn local_tab_span<'a>(app: &App, tab: TopTab, label: &'a str) -> Span<'a> {
    if app.shell.current_tab == tab {
        Span::styled(format!(" {label} "), selected_item_style())
    } else {
        Span::styled(format!(" {label} "), active_item_style())
    }
}

fn render_local_tabs(f: &mut Frame<'_>, area: Rect, app: &App) {
    let tabs = [
        (TopTab::Install, "Install"),
        (TopTab::Apps, "Apps"),
        (TopTab::Repos, "Repos"),
        (TopTab::Updates, "Updates"),
        (TopTab::Ppas, "PPAs"),
    ];
    let mut spans = vec![Span::raw(" ")];
    for (idx, (tab, label)) in tabs.iter().enumerate() {
        if idx > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(local_tab_span(app, *tab, label));
    }
    spans.push(Span::raw("   "));
    spans.push(Span::styled(
        if app.shell.focus == ShellFocus::Tool {
            "←/→ switch tabs"
        } else {
            "tool-local tabs"
        },
        muted_text_style(),
    ));
    render_strip_line(f, area, Line::from(spans));
}

fn render_usb_nav_strip(f: &mut Frame<'_>, area: Rect) {
    render_module_strip(
        f,
        area,
        "USB flow: ISO picker -> device picker -> confirm -> flashing",
    );
}

fn render_settings_nav_strip(f: &mut Frame<'_>, area: Rect) {
    render_module_strip(
        f,
        area,
        "Settings: category pane on the left, detail pane on the right",
    );
}

fn render_aisa_nav_strip(f: &mut Frame<'_>, area: Rect) {
    render_module_strip(
        f,
        area,
        "Aisa: streaming local chat, F6 model profiles, no tools or actions",
    );
}

fn render_shortcuts_nav_strip(f: &mut Frame<'_>, area: Rect) {
    render_module_strip(
        f,
        area,
        "Shortcuts: intent roles, preferred apps, and AIOS-managed bindings",
    );
}

fn render_wayfire_settings_nav_strip(f: &mut Frame<'_>, area: Rect) {
    render_module_strip(
        f,
        area,
        "Desktop shell: read-only Wayfire snapshot, no writes or reloads",
    );
}

fn render_module_strip(f: &mut Frame<'_>, area: Rect, text: &str) {
    render_strip_line(
        f,
        area,
        Line::from(vec![
            Span::raw(" "),
            Span::styled(text.to_string(), muted_text_style()),
        ]),
    );
}

fn render_strip_line(f: &mut Frame<'_>, area: Rect, line: Line<'_>) {
    let widget = Paragraph::new(vec![line]).block(
        Block::default()
            .borders(Borders::BOTTOM)
            .border_style(Style::default().fg(BORDER_DIM))
            .style(shell_surface_style()),
    );
    f.render_widget(widget, area);
}

fn muted_bold_style() -> Style {
    Style::default().fg(TEXT_MUTED).add_modifier(Modifier::BOLD)
}
