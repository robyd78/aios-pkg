use std::{
    io::{self},
    path::PathBuf,
    time::Duration,
};

use crossterm::{
    event::{self, Event, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
    Terminal,
};

use crate::app::{App, UiMode};

pub fn run(file: Option<PathBuf>) -> io::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let res = run_app(&mut terminal, file);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    res
}

fn run_app(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    file: Option<PathBuf>,
) -> io::Result<()> {
    let mut app = App::new(file);

    loop {
        if matches!(app.mode, UiMode::Installing) {
            app.install_spinner.tick();
        }

        terminal.draw(|f| {
            let size = f.area();

            let layout = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(3),
                    Constraint::Length(11),
                    Constraint::Min(5),
                    Constraint::Length(1),
                ])
                .split(size);

            // Header
            let mut header_text = "AIOS INSTALLER".to_string();
            if let Some(ok) = app.last_success {
                if ok {
                    header_text.push_str("  —  ✅ Installed");
                } else {
                    header_text.push_str("  —  ❌ Failed");
                }
            }

            let header = Paragraph::new(Line::from(vec![
                Span::styled(
                    r"  ▄████  ██▓ ▒█████   ██████ ",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw("  "),
                Span::styled(
                    "AIOS INSTALLER",
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
            ]))
            .block(Block::default().borders(Borders::ALL));
            f.render_widget(header, layout[0]);

            // Info area
            match app.mode {
                UiMode::PackagePrompt => {
                    // Package name input prompt
                    let mut lines: Vec<Line> = Vec::new();
                    lines.push(Line::from(Span::styled(
                        "Install by package name",
                        Style::default()
                            .fg(Color::Cyan)
                            .add_modifier(Modifier::BOLD),
                    )));
                    lines.push(Line::from(""));
                    lines.push(Line::from(
                        "Enter the name of a package to install via apt.",
                    ));
                    lines.push(Line::from(""));
                    lines.push(Line::from("Example: htop, yazi, neofetch"));
                    lines.push(Line::from(""));
                    lines.push(Line::from("Package name:"));
                    lines.push(Line::from(app.package_name_input.clone()));
                    lines.push(Line::from(""));
                    lines.push(Line::from("Keys: Enter = simulate install   q = quit"));

                    let info = Paragraph::new(lines).block(
                        Block::default()
                            .title(" AIOS INSTALLER ")
                            .borders(Borders::ALL),
                    );
                    f.render_widget(info, layout[1]);
                }
                _ => {
                    // Existing package info panel
                    let deps_block = if !app.missing_deps.is_empty() {
                        format!(
                            "Missing dependencies:\n  - {}",
                            app.missing_deps.join("\n  - ")
                        )
                    } else {
                        "Missing dependencies: none".to_string()
                    };

                    let will_block = if !app.will_install.is_empty() {
                        format!("Will install:\n  - {}", app.will_install.join("\n  - "))
                    } else {
                        "(Simulation: no additional packages)".to_string()
                    };

                    let safe_line = if app.safe_to_install {
                        Span::styled(
                            "Safe to install ✓",
                            Style::default()
                                .fg(Color::Green)
                                .add_modifier(Modifier::BOLD),
                        )
                    } else {
                        Span::styled(
                            "Unsafe to install ✗",
                            Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
                        )
                    };

                    let file_display = match &app.file {
                        Some(p) => p.display().to_string(),
                        None => app.install_target.clone(),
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
                        Line::from("Keys: [Enter]/i = install   q = quit"),
                    ];

                    let info = Paragraph::new(info_lines).block(
                        Block::default()
                            .title(" Package Info ")
                            .borders(Borders::ALL),
                    );
                    f.render_widget(info, layout[1]);
                }
            }

            // Output with state-aware title & colour
            let (out_title, out_color) = match (app.mode, app.last_success) {
                (UiMode::Installing, _) => (
                    format!(" {} Installing… ", app.install_spinner.frame()),
                    Color::Yellow,
                ),
                (UiMode::Done, Some(true)) => (" Output — ✅ Success ".to_string(), Color::Green),
                (UiMode::Done, Some(false)) => (" Output — ❌ Failed ".to_string(), Color::Red),
                _ => (" Output ".to_string(), Color::Cyan),
            };

            let output = Paragraph::new(app.logs.clone()).block(
                Block::default()
                    .title(out_title)
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(out_color)),
            );
            f.render_widget(output, layout[2]);

            // Footer
            let footer = Paragraph::new(
                "AIOS uses apt-get simulation before installing; dependencies are checked first.",
            )
            .style(Style::default().fg(Color::DarkGray));
            f.render_widget(footer, layout[3]);

            // Sudo modal overlay
            if matches!(app.mode, UiMode::SudoPrompt) {
                let area = centered_rect(50, 30, size);

                let mut lines: Vec<Line> = Vec::new();
                lines.push(Line::from(
                    "AIOS needs your password to install this package.",
                ));
                lines.push(Line::from(""));
                lines.push(Line::from("Password:"));

                let masked: String = "*".repeat(app.sudo_buffer.chars().count());
                lines.push(Line::from(masked));

                lines.push(Line::from(""));
                lines.push(Line::from("Enter: confirm   Esc: cancel"));

                if let Some(err) = &app.sudo_error {
                    lines.push(Line::from(""));
                    lines.push(Line::from(Span::styled(
                        err.clone(),
                        Style::default().fg(Color::Red),
                    )));
                }

                let block = Paragraph::new(lines).block(
                    Block::default()
                        .title(" Sudo Password ")
                        .borders(Borders::ALL)
                        .border_style(
                            Style::default()
                                .fg(Color::Cyan)
                                .add_modifier(Modifier::BOLD),
                        ),
                );

                f.render_widget(Clear, area);
                f.render_widget(block, area);
            }
        })?;

        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                match app.mode {
                    UiMode::PackagePrompt => match key.code {
                        KeyCode::Char('q') | KeyCode::Esc => break,
                        KeyCode::Enter => {
                            app.prepare_from_package_name();
                        }
                        KeyCode::Backspace => {
                            app.package_name_input.pop();
                        }
                        KeyCode::Char(c) => {
                            if !c.is_control() {
                                app.package_name_input.push(c);
                            }
                        }
                        _ => {}
                    },

                    UiMode::Info => match key.code {
                        KeyCode::Char('q') => break,
                        KeyCode::Enter | KeyCode::Char('i') => app.begin_sudo_prompt(),
                        _ => {}
                    },

                    UiMode::Done => match key.code {
                        KeyCode::Char('q') | KeyCode::Enter => break,
                        _ => {}
                    },

                    UiMode::SudoPrompt => match key.code {
                        KeyCode::Esc => {
                            app.mode = UiMode::Info;
                            app.sudo_buffer.clear();
                            app.sudo_error = None;
                            app.status = "Press Enter or 'i' to install, 'q' to quit.".to_string();
                        }
                        KeyCode::Enter => app.run_install_with_password(),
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

                    UiMode::Installing => {
                        // ignore keys while installing
                    }
                }
            }
        }
    }

    Ok(())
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
            const FRAMES: &[&str] = &[
                "⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏",
            ];
            Spinner::new(FRAMES, Duration::from_millis(90))
        }
    }
}
