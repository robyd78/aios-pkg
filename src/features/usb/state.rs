use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use crossterm::event::KeyCode;

use crate::features::usb::{
    devices::{detect_devices, DangerLevel, UsbDevice},
    flash::{start_flash_job, FlashResult},
    iso::{detect_isos, IsoEntry},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsbScreen {
    IsoPicker,
    DevicePicker,
    Confirm,
    Flashing,
    Done,
}

#[derive(Debug)]
pub struct UsbState {
    pub screen: UsbScreen,
    pub devices: Vec<UsbDevice>,
    pub selected_device: Option<usize>,
    pub isos: Vec<IsoEntry>,
    pub selected_iso_idx: Option<usize>,
    pub selected_iso: Option<PathBuf>,
    pub last_flash_ok: Option<bool>,
    pub last_flash_summary: Option<String>,
    pub flash_result: Option<Arc<Mutex<FlashResult>>>,
    pub flash_anim_tick: u64,
}

impl Default for UsbState {
    fn default() -> Self {
        Self {
            screen: UsbScreen::DevicePicker,
            devices: Vec::new(),
            selected_device: None,
            isos: Vec::new(),
            selected_iso_idx: None,
            selected_iso: None,
            last_flash_ok: None,
            last_flash_summary: None,
            flash_result: None,
            flash_anim_tick: 0,
        }
    }
}

impl UsbState {
    pub fn enter_module(&mut self) {
        self.refresh_discovery();
        if self.selected_iso.is_none() && !self.isos.is_empty() {
            self.screen = UsbScreen::IsoPicker;
        } else {
            self.screen = UsbScreen::DevicePicker;
        }
    }

    pub fn refresh_discovery(&mut self) {
        self.devices = detect_devices();
        self.isos = detect_isos();
        if self.selected_iso.is_none() {
            self.selected_iso_idx = if self.isos.is_empty() { None } else { Some(0) };
        } else if self.selected_iso_idx.is_none() && !self.isos.is_empty() {
            self.selected_iso_idx = Some(0);
        }
        if self.selected_device.is_none() && !self.devices.is_empty() {
            self.selected_device = Some(0);
        }
    }

    pub fn handle_key(&mut self, code: KeyCode) -> Option<String> {
        match self.screen {
            UsbScreen::IsoPicker => match code {
                KeyCode::Down | KeyCode::Char('j') => self.next_iso(),
                KeyCode::Up | KeyCode::Char('k') => self.prev_iso(),
                KeyCode::Enter => return Some(self.choose_iso()),
                KeyCode::Backspace | KeyCode::Char('b') => self.screen = UsbScreen::DevicePicker,
                _ => {}
            },
            UsbScreen::DevicePicker => match code {
                KeyCode::Down | KeyCode::Char('j') => self.next_device(),
                KeyCode::Up | KeyCode::Char('k') => self.prev_device(),
                KeyCode::Enter => return Some(self.select_device()),
                KeyCode::Char('i') => self.screen = UsbScreen::IsoPicker,
                KeyCode::Char('r') => {
                    self.refresh_discovery();
                    return Some("AIOS USB refreshed devices and ISO candidates.".to_string());
                }
                _ => {}
            },
            UsbScreen::Confirm => match code {
                KeyCode::Backspace | KeyCode::Char('b') => self.cancel_confirm(),
                KeyCode::Enter => return Some(self.confirm_flash()),
                _ => {}
            },
            UsbScreen::Flashing => {
                if let KeyCode::Char('r') = code {
                    return Some("AIOS USB: flash is already in progress.".to_string());
                }
            }
            UsbScreen::Done => match code {
                KeyCode::Enter | KeyCode::Backspace | KeyCode::Char('b') => {
                    self.screen = UsbScreen::DevicePicker;
                    return Some("AIOS USB returned to the device list.".to_string());
                }
                _ => {}
            },
        }
        None
    }

    pub fn tick(&mut self) {
        if self.screen != UsbScreen::Flashing {
            return;
        }
        self.flash_anim_tick = self.flash_anim_tick.saturating_add(1);

        let Some(shared) = self.flash_result.clone() else {
            return;
        };
        let Ok(result) = shared.lock() else {
            return;
        };
        if !result.done {
            return;
        }

        let ok = result.ok;
        let summary = result.summary.clone();
        drop(result);

        self.last_flash_ok = Some(ok);
        self.last_flash_summary = Some(summary);
        self.flash_result = None;
        self.screen = UsbScreen::Done;
    }

    pub fn footer_hint(&self) -> &'static str {
        match self.screen {
            UsbScreen::IsoPicker => "USB: ↑↓ = move   Enter = choose ISO   b = back   Esc = hub",
            UsbScreen::DevicePicker => {
                "USB: ↑↓ = move   Enter = select device   i = ISO picker   r = refresh   Esc = hub"
            }
            UsbScreen::Confirm => "USB: Enter = start flash   b = back   Esc = hub",
            UsbScreen::Flashing => "USB: flashing in progress   Esc = hub",
            UsbScreen::Done => "USB: Enter/b = back to device list   Esc = hub",
        }
    }

    fn next_iso(&mut self) {
        if self.isos.is_empty() {
            return;
        }
        let idx = self.selected_iso_idx.unwrap_or(0);
        self.selected_iso_idx = Some((idx + 1) % self.isos.len());
    }

    fn prev_iso(&mut self) {
        if self.isos.is_empty() {
            return;
        }
        let idx = self.selected_iso_idx.unwrap_or(0);
        self.selected_iso_idx = Some(if idx == 0 {
            self.isos.len() - 1
        } else {
            idx - 1
        });
    }

    fn choose_iso(&mut self) -> String {
        if let Some(idx) = self.selected_iso_idx {
            if let Some(entry) = self.isos.get(idx) {
                self.selected_iso = Some(entry.path.clone());
                self.screen = UsbScreen::DevicePicker;
                return format!("AIOS USB selected ISO: {}", entry.path.display());
            }
        }
        "AIOS USB: no ISO selected.".to_string()
    }

    fn next_device(&mut self) {
        if self.devices.is_empty() {
            return;
        }
        let idx = self.selected_device.unwrap_or(0);
        self.selected_device = Some((idx + 1) % self.devices.len());
    }

    fn prev_device(&mut self) {
        if self.devices.is_empty() {
            return;
        }
        let idx = self.selected_device.unwrap_or(0);
        self.selected_device = Some(if idx == 0 {
            self.devices.len() - 1
        } else {
            idx - 1
        });
    }

    fn select_device(&mut self) -> String {
        let Some(idx) = self.selected_device else {
            return "AIOS USB: no device selected.".to_string();
        };
        let Some(dev) = self.devices.get(idx) else {
            return "AIOS USB: selected device is unavailable.".to_string();
        };

        match dev.danger {
            DangerLevel::SystemDiskBlocked => {
                format!("AIOS USB refuses to flash system disk /dev/{}.", dev.name)
            }
            _ => {
                self.screen = UsbScreen::Confirm;
                format!("AIOS USB target selected: /dev/{}", dev.name)
            }
        }
    }

    fn cancel_confirm(&mut self) {
        self.screen = UsbScreen::DevicePicker;
    }

    fn confirm_flash(&mut self) -> String {
        let Some(idx) = self.selected_device else {
            return "AIOS USB: no device selected.".to_string();
        };
        let Some(dev) = self.devices.get(idx).cloned() else {
            return "AIOS USB: selected device is unavailable.".to_string();
        };
        if matches!(dev.danger, DangerLevel::SystemDiskBlocked) {
            self.screen = UsbScreen::DevicePicker;
            return format!("AIOS USB safety check blocked /dev/{}.", dev.name);
        }
        let Some(iso_path) = self.selected_iso.clone() else {
            return "AIOS USB: choose an ISO first.".to_string();
        };

        self.last_flash_ok = None;
        self.last_flash_summary = None;
        self.flash_result = Some(start_flash_job(iso_path.clone(), dev.name.clone()));
        self.flash_anim_tick = 0;
        self.screen = UsbScreen::Flashing;
        format!(
            "AIOS USB started flashing {} -> /dev/{}",
            iso_path.display(),
            dev.name
        )
    }
}
