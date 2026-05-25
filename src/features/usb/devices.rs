use serde::Deserialize;
use std::process::Command;

#[derive(Debug, Clone)]
pub enum DangerLevel {
    SafeRemovable,
    UsbExternalWarn,
    OtherInternal,
    SystemDiskBlocked,
}

#[derive(Debug, Clone)]
pub struct UsbDevice {
    pub name: String,
    pub size: String,
    pub model: String,
    pub label: Option<String>,
    pub encrypted: bool,
    pub danger: DangerLevel,
}

impl UsbDevice {
    pub fn display_name(&self) -> String {
        let mut base = format!("/dev/{}  {}  {}", self.name, self.size, self.model);
        if let Some(label) = &self.label {
            if !label.is_empty() {
                base.push_str(&format!("  (label: {label})"));
            }
        }
        if self.encrypted {
            base.push_str("  [ENCRYPTED]");
        }
        base
    }
}

#[derive(Debug, Deserialize)]
struct LsblkOutput {
    #[serde(rename = "blockdevices")]
    block_devices: Vec<LsblkDevice>,
}

#[derive(Debug, Deserialize)]
struct LsblkDevice {
    name: String,
    size: Option<String>,
    #[serde(rename = "type")]
    dev_type: String,
    rm: Option<bool>,
    model: Option<String>,
    tran: Option<String>,
    mountpoint: Option<String>,
    label: Option<String>,
    fstype: Option<String>,
    children: Option<Vec<LsblkDevice>>,
}

pub fn detect_devices() -> Vec<UsbDevice> {
    let output = match Command::new("lsblk")
        .args([
            "-J",
            "-o",
            "NAME,SIZE,TYPE,RM,MODEL,TRAN,MOUNTPOINT,LABEL,FSTYPE",
        ])
        .output()
    {
        Ok(out) => out,
        Err(_) => return Vec::new(),
    };
    if !output.status.success() {
        return Vec::new();
    }

    let Ok(json) = String::from_utf8(output.stdout) else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_str::<LsblkOutput>(&json) else {
        return Vec::new();
    };

    let system_disk_name = find_root_disk(&parsed.block_devices);
    let mut devices = Vec::new();

    for dev in &parsed.block_devices {
        if dev.dev_type != "disk" {
            continue;
        }
        devices.push(UsbDevice {
            name: dev.name.clone(),
            size: dev.size.clone().unwrap_or_else(|| "?".into()),
            model: dev.model.clone().unwrap_or_else(|| "Unknown".into()),
            label: gather_disk_label(dev),
            encrypted: disk_is_encrypted(dev),
            danger: classify_disk(dev, system_disk_name.as_deref()),
        });
    }

    devices
}

fn classify_disk(dev: &LsblkDevice, system_disk_name: Option<&str>) -> DangerLevel {
    if let Some(sys) = system_disk_name {
        if dev.name == sys {
            return DangerLevel::SystemDiskBlocked;
        }
    }

    let removable = dev.rm.unwrap_or(false);
    let is_usb = matches!(dev.tran.as_deref(), Some("usb"));

    if removable {
        DangerLevel::SafeRemovable
    } else if is_usb {
        DangerLevel::UsbExternalWarn
    } else {
        DangerLevel::OtherInternal
    }
}

fn gather_disk_label(dev: &LsblkDevice) -> Option<String> {
    if let Some(label) = &dev.label {
        if !label.is_empty() {
            return Some(label.clone());
        }
    }
    if let Some(children) = &dev.children {
        for child in children {
            if let Some(label) = gather_disk_label(child) {
                return Some(label);
            }
        }
    }
    None
}

fn disk_is_encrypted(dev: &LsblkDevice) -> bool {
    if let Some(fs) = &dev.fstype {
        let lower = fs.to_lowercase();
        if lower.contains("luks") || lower == "crypto_luks" {
            return true;
        }
    }
    if let Some(children) = &dev.children {
        for child in children {
            if disk_is_encrypted(child) {
                return true;
            }
        }
    }
    false
}

fn find_root_disk(devs: &[LsblkDevice]) -> Option<String> {
    for dev in devs {
        if let Some(name) = find_root_disk_recursive(dev, None) {
            return Some(name);
        }
    }
    None
}

fn find_root_disk_recursive(dev: &LsblkDevice, current_disk: Option<&str>) -> Option<String> {
    let this_disk = if dev.dev_type == "disk" {
        Some(dev.name.as_str())
    } else {
        current_disk
    };
    if let Some(mp) = &dev.mountpoint {
        if mp == "/" {
            return this_disk.map(|s| s.to_string());
        }
    }
    if let Some(children) = &dev.children {
        for child in children {
            if let Some(name) = find_root_disk_recursive(child, this_disk) {
                return Some(name);
            }
        }
    }
    None
}
