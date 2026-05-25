use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{List, ListItem, Paragraph},
    Frame,
};

use crate::{
    features::usb::{
        devices::DangerLevel,
        state::{UsbScreen, UsbState},
    },
    hub::shell::{
        danger_bold_style, info_block, info_style, modal_block, muted_text_style,
        success_bold_style, warning_bold_style,
    },
};

pub fn render(frame: &mut Frame<'_>, area: Rect, usb: &UsbState) {
    match usb.screen {
        UsbScreen::IsoPicker => draw_iso_picker(frame, area, usb),
        UsbScreen::DevicePicker => draw_device_picker(frame, area, usb),
        UsbScreen::Confirm => draw_confirm(frame, area, usb),
        UsbScreen::Flashing => draw_flashing(frame, area, usb),
        UsbScreen::Done => draw_done(frame, area, usb),
    }
}

fn draw_iso_picker(frame: &mut Frame<'_>, area: Rect, usb: &UsbState) {
    let chunks = workspace_chunks(area);
    let header = Paragraph::new("AIOS USB — Select ISO image")
        .style(info_style())
        .block(info_block(" AIOS USB "));
    frame.render_widget(header, chunks[0]);

    let items: Vec<ListItem> = if usb.isos.is_empty() {
        vec![ListItem::new("No ISO files found in common locations.")]
    } else {
        usb.isos
            .iter()
            .enumerate()
            .map(|(i, iso)| {
                let style = if usb.selected_iso_idx == Some(i) {
                    warning_bold_style()
                } else {
                    Style::default()
                };
                ListItem::new(Span::raw(iso.display_name())).style(style)
            })
            .collect()
    };
    frame.render_widget(
        List::new(items).block(info_block(" ISO Images ")),
        chunks[1],
    );

    let footer = Paragraph::new("Enter = choose ISO   b = back   Esc = Hub")
        .style(muted_text_style())
        .block(info_block(" Help "));
    frame.render_widget(footer, chunks[2]);
}

fn draw_device_picker(frame: &mut Frame<'_>, area: Rect, usb: &UsbState) {
    let chunks = workspace_chunks(area);
    let iso_info = usb
        .selected_iso
        .as_ref()
        .map(|path| format!("ISO: {}", path.display()))
        .unwrap_or_else(|| "ISO: none selected".to_string());
    let header = Paragraph::new(format!("AIOS USB — Select target device ({iso_info})"))
        .style(info_style())
        .block(info_block(" AIOS USB "));
    frame.render_widget(header, chunks[0]);

    let items: Vec<ListItem> = usb
        .devices
        .iter()
        .enumerate()
        .map(|(i, dev)| {
            let (fg, label) = match dev.danger {
                DangerLevel::SafeRemovable => (Color::Green, "USB STICK (SAFE TARGET)"),
                DangerLevel::UsbExternalWarn => (Color::Yellow, "USB DRIVE (UNKNOWN CONTENT)"),
                DangerLevel::OtherInternal => (Color::Yellow, "NON-USB DISK (HIGH RISK)"),
                DangerLevel::SystemDiskBlocked => (Color::Red, "SYSTEM DISK (BLOCKED)"),
            };
            let style = if usb.selected_device == Some(i) {
                warning_bold_style()
            } else {
                Style::default()
            };
            ListItem::new(Line::from(vec![
                Span::styled(dev.display_name(), Style::default().fg(fg)),
                Span::raw("  "),
                Span::styled(
                    format!("[{}]", label),
                    Style::default().fg(fg).add_modifier(Modifier::BOLD),
                ),
            ]))
            .style(style)
        })
        .collect();
    frame.render_widget(List::new(items).block(info_block(" Devices ")), chunks[1]);

    let footer = Paragraph::new(
        "↑↓ = move   Enter = select device   i = ISO picker   r = refresh   Esc = Hub",
    )
    .style(muted_text_style())
    .block(info_block(" Help "));
    frame.render_widget(footer, chunks[2]);
}

fn draw_confirm(frame: &mut Frame<'_>, area: Rect, usb: &UsbState) {
    let chunks = workspace_chunks(area);
    let header = Paragraph::new("AIOS USB — Confirm target device")
        .style(info_style())
        .block(info_block(" AIOS USB "));
    frame.render_widget(header, chunks[0]);

    let body_lines = if let Some(idx) = usb.selected_device {
        if let Some(dev) = usb.devices.get(idx) {
            let (style, warning_line) = match dev.danger {
                DangerLevel::SafeRemovable => {
                    (success_bold_style(), "This looks like removable media.")
                }
                DangerLevel::UsbExternalWarn => (
                    warning_bold_style(),
                    "USB disk with unknown contents. Flashing will erase all data.",
                ),
                DangerLevel::OtherInternal => (
                    warning_bold_style(),
                    "Non-USB disk. Treat as high risk. Flashing will erase all data.",
                ),
                DangerLevel::SystemDiskBlocked => (
                    danger_bold_style(),
                    "SYSTEM DISK (BLOCKED) — this should not be flashable.",
                ),
            };
            let mut lines = Vec::new();
            lines.push(Line::from(format!("Target: /dev/{}", dev.name)));
            lines.push(Line::from(format!("Size:   {}", dev.size)));
            lines.push(Line::from(format!("Model:  {}", dev.model)));
            if let Some(label) = &dev.label {
                if !label.is_empty() {
                    lines.push(Line::from(format!("Label:  {label}")));
                }
            }
            if dev.encrypted {
                lines.push(Line::from("Detected encrypted partitions on this device."));
            }
            if let Some(iso) = &usb.selected_iso {
                lines.push(Line::from(""));
                lines.push(Line::from(format!("ISO: {}", iso.display())));
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(warning_line, style)));
            lines.push(Line::from(""));
            lines.push(Line::from(
                "Enter = start flashing with dd. This will erase the device.",
            ));
            lines.push(Line::from("b = back to device list   Esc = Hub"));
            lines
        } else {
            vec![Line::from("No device selected.")]
        }
    } else {
        vec![Line::from("No device selected.")]
    };

    frame.render_widget(
        Paragraph::new(body_lines).block(modal_block(" Confirmation ")),
        chunks[1],
    );

    let footer = Paragraph::new("Enter = flash   b = back   Esc = Hub")
        .style(muted_text_style())
        .block(info_block(" Help "));
    frame.render_widget(footer, chunks[2]);
}

fn draw_flashing(frame: &mut Frame<'_>, area: Rect, usb: &UsbState) {
    let chunks = workspace_chunks(area);
    let header = Paragraph::new("AIOS USB — Flashing in progress")
        .style(info_style())
        .block(info_block(" AIOS USB "));
    frame.render_widget(header, chunks[0]);

    let spinner_frames = ["⠁", "⠃", "⠇", "⠧", "⠷", "⠿", "⠷", "⠧", "⠇", "⠃"];
    let spinner = spinner_frames[(usb.flash_anim_tick as usize) % spinner_frames.len()];
    let bar_width: usize = 40;
    let pos = (usb.flash_anim_tick as usize) % bar_width;
    let mut bar = String::new();
    for i in 0..bar_width {
        bar.push(if i == pos { '█' } else { '░' });
    }

    let lines = vec![
        Line::from(Span::styled(
            format!("Flashing…  {spinner}"),
            warning_bold_style(),
        )),
        Line::from(""),
        Line::from(bar),
        Line::from(""),
        Line::from("Please wait. This may take several minutes."),
        Line::from("Do not remove the USB device or power off the machine."),
    ];
    frame.render_widget(
        Paragraph::new(lines).block(modal_block(" Flashing ")),
        chunks[1],
    );

    let footer = Paragraph::new("Flashing is running in the background. Esc = Hub")
        .style(muted_text_style())
        .block(info_block(" Help "));
    frame.render_widget(footer, chunks[2]);
}

fn draw_done(frame: &mut Frame<'_>, area: Rect, usb: &UsbState) {
    let chunks = workspace_chunks(area);
    let header = Paragraph::new("AIOS USB — Flash result")
        .style(info_style())
        .block(info_block(" AIOS USB "));
    frame.render_widget(header, chunks[0]);

    let (title, style, details) = match usb.last_flash_ok {
        Some(true) => (
            "Flash completed successfully!",
            success_bold_style(),
            usb.last_flash_summary
                .clone()
                .unwrap_or_else(|| "USB image write completed.".to_string()),
        ),
        Some(false) => (
            "Flash failed",
            danger_bold_style(),
            usb.last_flash_summary
                .clone()
                .unwrap_or_else(|| "Unknown flash error.".to_string()),
        ),
        None => (
            "No flash has been performed yet.",
            warning_bold_style(),
            "This screen should only appear after a flash attempt.".to_string(),
        ),
    };

    let lines = vec![
        Line::from(Span::styled(title, style)),
        Line::from(""),
        Line::from(details),
        Line::from(""),
        Line::from("Enter/b = back to device list   Esc = Hub"),
    ];
    frame.render_widget(Paragraph::new(lines).block(info_block(" Done ")), chunks[1]);

    let footer = Paragraph::new("Enter/b = back   Esc = Hub")
        .style(muted_text_style())
        .block(info_block(" Help "));
    frame.render_widget(footer, chunks[2]);
}

fn workspace_chunks(area: Rect) -> Vec<Rect> {
    Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(5),
            Constraint::Length(3),
        ])
        .split(area)
        .to_vec()
}
