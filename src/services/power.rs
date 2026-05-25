use std::{
    error::Error,
    fmt, fs,
    fs::OpenOptions,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::Sender,
    thread,
    time::Duration,
};

use crate::hub::events::{AppEvent, SettingsEvent};
use crate::services::commands::run_sudo_command_with_password;
use zbus::{blocking::Connection, message::Type, MatchRule};

#[derive(Debug, Clone, PartialEq)]
pub struct PowerState {
    pub battery: Option<BatteryInfo>,
    pub ac_online: Option<bool>,
    pub current_profile: Option<PowerProfile>,
    pub available_profiles: Vec<PowerProfileOption>,
    pub capabilities: PowerCapabilities,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BatteryInfo {
    pub percentage: Option<f32>,
    pub state: BatteryState,
    pub time_remaining: Option<Duration>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PowerCapabilities {
    pub battery_thresholds: Option<BatteryChargeThresholds>,
    pub battery_health: Option<BatteryHealthInfo>,
    pub profile_actions: Vec<PowerProfileAction>,
    pub battery_aware_profiles: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryChargeThresholds {
    pub start_percent: u8,
    pub end_percent: u8,
    pub enabled: bool,
    pub verified: bool,
    pub requires_elevation: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BatteryHealthInfo {
    pub health: Option<String>,
    pub cycle_count: Option<u32>,
    pub capacity_level: Option<String>,
    pub technology: Option<String>,
    pub manufacturer: Option<String>,
    pub model_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerProfileAction {
    pub name: String,
    pub description: String,
    pub is_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatteryState {
    Charging,
    Discharging,
    Empty,
    FullyCharged,
    PendingCharge,
    PendingDischarge,
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerProfileOption {
    pub profile: PowerProfile,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PowerProfile {
    PowerSaver,
    Balanced,
    Performance,
    Unknown(String),
}

impl PowerProfile {
    pub fn as_cli_value(&self) -> &str {
        match self {
            Self::PowerSaver => "power-saver",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
            Self::Unknown(value) => value.as_str(),
        }
    }

    fn parse(value: &str) -> Self {
        match value.trim() {
            "power-saver" => Self::PowerSaver,
            "balanced" => Self::Balanced,
            "performance" => Self::Performance,
            other => Self::Unknown(other.to_string()),
        }
    }
}

#[derive(Debug)]
pub enum PowerServiceError {
    CommandFailed {
        command: &'static str,
        stderr: String,
    },
    PermissionDenied {
        context: &'static str,
        details: String,
    },
    Parse {
        context: &'static str,
        details: String,
    },
}

impl fmt::Display for PowerServiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CommandFailed { command, stderr } => {
                write!(f, "{command} failed: {}", stderr.trim())
            }
            Self::PermissionDenied { context, details } => {
                write!(f, "{context}: {details}")
            }
            Self::Parse { context, details } => write!(f, "{context} parse failed: {details}"),
        }
    }
}

impl Error for PowerServiceError {}

#[derive(Debug, Default, Clone, Copy)]
pub struct PowerService;

impl PowerService {
    pub fn new() -> Self {
        Self
    }

    pub fn spawn_upower_change_watcher(
        tx: Sender<AppEvent>,
    ) -> zbus::Result<thread::JoinHandle<()>> {
        let connection = Connection::system()?;
        Ok(thread::spawn(move || {
            let _ = watch_upower_changes(connection, tx);
        }))
    }

    pub fn read_state(&self) -> Result<PowerState, PowerServiceError> {
        let battery_device = pick_upower_device(DeviceKind::Battery)?;
        let ac_device = pick_upower_device(DeviceKind::LinePower)?;

        let battery = match battery_device {
            Some(ref device) => {
                let output = run_command("upower", &["-i", device.as_str()])?;
                parse_battery_info(&output)?
            }
            None => None,
        };

        let ac_online = match ac_device {
            Some(ref device) => {
                let output = run_command("upower", &["-i", device.as_str()])?;
                parse_line_power_online(&output)?
            }
            None => None,
        };

        let profiles_output = run_command("powerprofilesctl", &["list"])?;
        let available_profiles = parse_available_profiles(&profiles_output)?;

        let current_output = run_command("powerprofilesctl", &["get"])?;
        let current_profile = parse_current_profile(&current_output)?;

        let capabilities = self.read_capabilities(battery_device.as_deref())?;

        Ok(PowerState {
            battery,
            ac_online,
            current_profile,
            available_profiles,
            capabilities,
        })
    }

    pub fn set_power_profile(&self, profile: PowerProfile) -> Result<(), PowerServiceError> {
        run_command("powerprofilesctl", &["set", profile.as_cli_value()]).map(|_| ())
    }

    pub fn set_battery_charge_thresholds(
        &self,
        start_percent: u8,
        end_percent: u8,
        password: Option<&str>,
    ) -> Result<(), PowerServiceError> {
        validate_thresholds(start_percent, end_percent)?;

        let battery_device =
            pick_upower_device(DeviceKind::Battery)?.ok_or_else(|| PowerServiceError::Parse {
                context: "battery care",
                details: "no active battery device found".to_string(),
            })?;
        let battery_dir = active_battery_sysfs_dir()?;
        let (start_path, end_path) = battery_threshold_paths(&battery_dir);

        let upower_enable_result = if can_write_thresholds_directly(&start_path, &end_path) {
            write_threshold_value(&start_path, start_percent)?;
            write_threshold_value(&end_path, end_percent)?;
            let _ = refresh_upower_device(&battery_device);
            let result = set_upower_threshold_enabled(&battery_device, true);
            if result.is_ok() {
                let _ = refresh_upower_device(&battery_device);
            }
            result
        } else {
            let Some(password) = password else {
                return Err(PowerServiceError::PermissionDenied {
                    context: "battery care",
                    details: "administrator access is required to change charge limits".to_string(),
                });
            };

            write_thresholds_with_password(
                &start_path,
                &end_path,
                start_percent,
                end_percent,
                password,
            )?;
            let _ = refresh_upower_device_with_password(&battery_device, password);
            let result =
                set_upower_threshold_enabled_with_password(&battery_device, true, password);
            if result.is_ok() {
                let _ = refresh_upower_device_with_password(&battery_device, password);
            }
            result
        };

        match verify_threshold_configuration(
            Some(&battery_device),
            start_percent,
            end_percent,
            true,
        ) {
            Ok(()) => Ok(()),
            Err(verify_err) => {
                match verify_sysfs_threshold_values(&battery_dir, start_percent, end_percent) {
                    Ok(()) => Ok(()),
                    Err(sysfs_err) => match upower_enable_result {
                        Err(err @ PowerServiceError::PermissionDenied { .. })
                        | Err(err @ PowerServiceError::CommandFailed { .. }) => Err(err),
                        Err(err) => Err(err),
                        Ok(()) => Err(match verify_err {
                            PowerServiceError::Parse { .. } => verify_err,
                            _ => sysfs_err,
                        }),
                    },
                }
            }
        }
    }

    pub fn set_battery_charge_threshold_enabled(
        &self,
        enabled: bool,
        password: Option<&str>,
    ) -> Result<(), PowerServiceError> {
        let battery_device =
            pick_upower_device(DeviceKind::Battery)?.ok_or_else(|| PowerServiceError::Parse {
                context: "battery care",
                details: "no active battery device found".to_string(),
            })?;

        match set_upower_threshold_enabled(&battery_device, enabled) {
            Ok(()) => {
                let _ = refresh_upower_device(&battery_device);
            }
            Err(PowerServiceError::PermissionDenied { .. })
            | Err(PowerServiceError::CommandFailed { .. }) => {
                let Some(password) = password else {
                    return Err(PowerServiceError::PermissionDenied {
                        context: "battery care",
                        details:
                            "administrator access is required to change battery care enablement"
                                .to_string(),
                    });
                };
                set_upower_threshold_enabled_with_password(&battery_device, enabled, password)?;
                let _ = refresh_upower_device_with_password(&battery_device, password);
            }
            Err(err) => return Err(err),
        }

        let expected = self
            .read_capabilities(Some(&battery_device))?
            .battery_thresholds
            .ok_or_else(|| PowerServiceError::Parse {
                context: "battery care",
                details: "threshold support disappeared after updating enablement".to_string(),
            })?;

        if expected.enabled == enabled {
            Ok(())
        } else {
            Err(PowerServiceError::Parse {
                context: "battery care",
                details: format!(
                    "threshold enablement verification failed: expected {enabled}, got {}",
                    expected.enabled
                ),
            })
        }
    }

    pub fn read_capabilities(
        &self,
        battery_device: Option<&str>,
    ) -> Result<PowerCapabilities, PowerServiceError> {
        let battery_sysfs = battery_device
            .and_then(upower_device_sysfs_name)
            .map(|name| PathBuf::from("/sys/class/power_supply").join(name));

        let battery_thresholds = battery_sysfs
            .as_deref()
            .map(read_battery_thresholds)
            .transpose()?
            .flatten();

        let battery_health = battery_sysfs
            .as_deref()
            .map(read_battery_health)
            .transpose()?
            .flatten();

        let actions_output = run_command("powerprofilesctl", &["list-actions"])?;
        let profile_actions = parse_profile_actions(&actions_output)?;

        let battery_aware_output = run_command("powerprofilesctl", &["query-battery-aware"])?;
        let battery_aware_profiles = parse_battery_aware_support(&battery_aware_output)?;

        Ok(PowerCapabilities {
            battery_thresholds,
            battery_health,
            profile_actions,
            battery_aware_profiles,
        })
    }
}

fn watch_upower_changes(connection: Connection, tx: Sender<AppEvent>) -> zbus::Result<()> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender("org.freedesktop.UPower")?
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .build();
    let mut messages =
        zbus::blocking::MessageIterator::for_match_rule(rule, &connection, Some(16))?;

    for message in &mut messages {
        let Ok(message) = message else {
            continue;
        };
        let header = message.header();
        let Some(path) = header.path() else {
            continue;
        };
        if !is_upower_power_device_path(path.as_str()) {
            continue;
        }
        if tx
            .send(AppEvent::Settings(SettingsEvent::PowerChanged))
            .is_err()
        {
            break;
        }
    }

    Ok(())
}

fn is_upower_power_device_path(path: &str) -> bool {
    path.starts_with("/org/freedesktop/UPower/devices/battery_")
        || path.starts_with("/org/freedesktop/UPower/devices/line_power_")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeviceKind {
    Battery,
    LinePower,
}

fn pick_upower_device(kind: DeviceKind) -> Result<Option<String>, PowerServiceError> {
    let output = run_command("upower", &["-e"])?;
    Ok(match kind {
        DeviceKind::Battery => output
            .lines()
            .map(str::trim)
            .find(|line| line.starts_with("/org/freedesktop/UPower/devices/battery_"))
            .map(str::to_string),
        DeviceKind::LinePower => output
            .lines()
            .map(str::trim)
            .find(|line| line.ends_with("/line_power_AC"))
            .map(str::to_string)
            .or_else(|| {
                output
                    .lines()
                    .map(str::trim)
                    .find(|line| line.starts_with("/org/freedesktop/UPower/devices/line_power_"))
                    .map(str::to_string)
            }),
    })
}

fn run_command(command: &'static str, args: &[&str]) -> Result<String, PowerServiceError> {
    let output = Command::new(command).args(args).output().map_err(|err| {
        PowerServiceError::CommandFailed {
            command,
            stderr: err.to_string(),
        }
    })?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        Err(PowerServiceError::CommandFailed { command, stderr })
    }
}

fn parse_battery_info(output: &str) -> Result<Option<BatteryInfo>, PowerServiceError> {
    let present = parse_bool_field(output, "present");
    if matches!(present, Some(false)) {
        return Ok(None);
    }

    let state = parse_required_field(output, "state").map(parse_battery_state)?;
    let percentage = parse_percentage_field(output, "percentage")?;
    let time_remaining = parse_duration_field(output, "time to empty")
        .or_else(|| parse_duration_field(output, "time to full"));

    Ok(Some(BatteryInfo {
        percentage,
        state,
        time_remaining,
    }))
}

fn parse_line_power_online(output: &str) -> Result<Option<bool>, PowerServiceError> {
    Ok(parse_bool_field(output, "online"))
}

fn parse_available_profiles(output: &str) -> Result<Vec<PowerProfileOption>, PowerServiceError> {
    let mut profiles = Vec::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if trimmed.starts_with("CpuDriver:")
            || trimmed.starts_with("PlatformDriver:")
            || trimmed.starts_with("Driver:")
            || trimmed.starts_with("Degraded:")
        {
            continue;
        }

        let is_active = trimmed.starts_with('*');
        let profile_name = trimmed.trim_start_matches('*').trim_end_matches(':').trim();
        if profile_name.is_empty() {
            continue;
        }

        if matches!(profile_name, "CpuDriver" | "PlatformDriver" | "Degraded") {
            continue;
        }

        profiles.push(PowerProfileOption {
            profile: PowerProfile::parse(profile_name),
            is_active,
        });
    }

    if profiles.is_empty() {
        return Err(PowerServiceError::Parse {
            context: "powerprofilesctl list",
            details: "no profiles found".to_string(),
        });
    }

    Ok(profiles)
}

fn parse_current_profile(output: &str) -> Result<Option<PowerProfile>, PowerServiceError> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    Ok(Some(PowerProfile::parse(trimmed)))
}

fn parse_profile_actions(output: &str) -> Result<Vec<PowerProfileAction>, PowerServiceError> {
    let mut actions = Vec::new();
    let mut current_name: Option<String> = None;
    let mut current_description: Option<String> = None;
    let mut current_enabled: Option<bool> = None;

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if let Some(action) = build_profile_action(
                current_name.take(),
                current_description.take(),
                current_enabled.take(),
            )? {
                actions.push(action);
            }
            continue;
        }

        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };

        match key.trim() {
            "Name" => current_name = Some(value.trim().to_string()),
            "Description" => current_description = Some(value.trim().to_string()),
            "Enabled" => current_enabled = Some(parse_bool_value(value.trim())),
            _ => {}
        }
    }

    if let Some(action) = build_profile_action(current_name, current_description, current_enabled)?
    {
        actions.push(action);
    }

    Ok(actions)
}

fn build_profile_action(
    name: Option<String>,
    description: Option<String>,
    enabled: Option<bool>,
) -> Result<Option<PowerProfileAction>, PowerServiceError> {
    let Some(name) = name else {
        return Ok(None);
    };

    let description = description.ok_or_else(|| PowerServiceError::Parse {
        context: "powerprofilesctl list-actions",
        details: format!("missing description for action {name}"),
    })?;
    let is_enabled = enabled.ok_or_else(|| PowerServiceError::Parse {
        context: "powerprofilesctl list-actions",
        details: format!("missing enabled state for action {name}"),
    })?;

    Ok(Some(PowerProfileAction {
        name,
        description,
        is_enabled,
    }))
}

fn parse_battery_aware_support(output: &str) -> Result<Option<bool>, PowerServiceError> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let Some((_, value)) = trimmed.rsplit_once(':') else {
        return Err(PowerServiceError::Parse {
            context: "powerprofilesctl query-battery-aware",
            details: "missing ':' separator".to_string(),
        });
    };

    Ok(Some(parse_bool_value(value.trim())))
}

fn parse_required_field<'a>(
    output: &'a str,
    key: &'static str,
) -> Result<&'a str, PowerServiceError> {
    parse_field(output, key).ok_or_else(|| PowerServiceError::Parse {
        context: "upower",
        details: format!("missing field: {key}"),
    })
}

fn parse_field<'a>(output: &'a str, key: &str) -> Option<&'a str> {
    output.lines().find_map(|line| {
        let trimmed = line.trim();
        let (left, right) = trimmed.split_once(':')?;
        if left.trim() == key {
            Some(right.trim())
        } else {
            None
        }
    })
}

fn parse_bool_field(output: &str, key: &str) -> Option<bool> {
    parse_optional_bool(parse_field(output, key)?)
}

fn parse_bool_value(value: &str) -> bool {
    matches!(value, "yes" | "true" | "True")
}

fn parse_optional_bool(value: &str) -> Option<bool> {
    match value {
        "yes" | "true" | "True" => Some(true),
        "no" | "false" | "False" => Some(false),
        _ => None,
    }
}

fn parse_percentage_field(output: &str, key: &str) -> Result<Option<f32>, PowerServiceError> {
    let Some(value) = parse_field(output, key) else {
        return Ok(None);
    };

    let number = value.trim_end_matches('%').trim();
    number
        .parse::<f32>()
        .map(Some)
        .map_err(|err| PowerServiceError::Parse {
            context: "upower percentage",
            details: err.to_string(),
        })
}

fn parse_duration_field(output: &str, key: &str) -> Option<Duration> {
    let raw = parse_field(output, key)?;
    parse_duration_text(raw)
}

fn parse_duration_text(raw: &str) -> Option<Duration> {
    let mut parts = raw.split_whitespace();
    let value = parts.next()?.parse::<f64>().ok()?;
    let unit = parts.next()?;

    let seconds = match unit {
        "second" | "seconds" => value,
        "minute" | "minutes" => value * 60.0,
        "hour" | "hours" => value * 60.0 * 60.0,
        "day" | "days" => value * 60.0 * 60.0 * 24.0,
        _ => return None,
    };

    Some(Duration::from_secs_f64(seconds))
}

fn parse_battery_state(value: &str) -> BatteryState {
    match value {
        "charging" => BatteryState::Charging,
        "discharging" => BatteryState::Discharging,
        "empty" => BatteryState::Empty,
        "fully-charged" => BatteryState::FullyCharged,
        "pending-charge" => BatteryState::PendingCharge,
        "pending-discharge" => BatteryState::PendingDischarge,
        other => BatteryState::Unknown(other.to_string()),
    }
}

fn upower_device_name(device_path: &str) -> Option<&str> {
    device_path.rsplit('/').next()
}

fn upower_device_sysfs_name(device_path: &str) -> Option<&str> {
    let raw = upower_device_name(device_path)?;
    raw.strip_prefix("battery_")
        .or_else(|| raw.strip_prefix("line_power_"))
        .or(Some(raw))
}

fn read_battery_thresholds(
    battery_dir: &Path,
) -> Result<Option<BatteryChargeThresholds>, PowerServiceError> {
    let (start_path, end_path) = battery_threshold_paths(battery_dir);
    let start = read_sysfs_u8(battery_dir, "charge_control_start_threshold")?;
    let end = read_sysfs_u8(battery_dir, "charge_control_end_threshold")?;
    let upower = read_upower_threshold_status_for_dir(battery_dir)?;

    match (start, end) {
        (Some(start_percent), Some(end_percent)) => Ok(Some(BatteryChargeThresholds {
            start_percent,
            end_percent,
            enabled: upower.as_ref().map(|status| status.enabled).unwrap_or(true),
            verified: upower
                .as_ref()
                .map(|status| {
                    !status.enabled
                        || (status.start_percent == start_percent
                            && status.end_percent == end_percent)
                })
                .unwrap_or(false),
            requires_elevation: !can_write_thresholds_directly(&start_path, &end_path),
        })),
        _ => Ok(None),
    }
}

#[derive(Debug, Clone, Copy)]
struct UpowerThresholdStatus {
    start_percent: u8,
    end_percent: u8,
    enabled: bool,
}

fn active_battery_sysfs_dir() -> Result<PathBuf, PowerServiceError> {
    let battery_device =
        pick_upower_device(DeviceKind::Battery)?.ok_or_else(|| PowerServiceError::Parse {
            context: "battery care",
            details: "no active battery device found".to_string(),
        })?;

    let device_name =
        upower_device_sysfs_name(&battery_device).ok_or_else(|| PowerServiceError::Parse {
            context: "battery care",
            details: "could not resolve the active battery device".to_string(),
        })?;

    Ok(PathBuf::from("/sys/class/power_supply").join(device_name))
}

fn read_upower_threshold_status_for_dir(
    battery_dir: &Path,
) -> Result<Option<UpowerThresholdStatus>, PowerServiceError> {
    let device_name = battery_dir
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| PowerServiceError::Parse {
            context: "battery care",
            details: format!(
                "could not resolve battery name from {}",
                battery_dir.display()
            ),
        })?;

    let object_path = format!("/org/freedesktop/UPower/devices/battery_{device_name}");
    let start = read_busctl_u32(
        &object_path,
        "org.freedesktop.UPower.Device",
        "ChargeStartThreshold",
    )?;
    let end = read_busctl_u32(
        &object_path,
        "org.freedesktop.UPower.Device",
        "ChargeEndThreshold",
    )?;
    let enabled = read_busctl_bool(
        &object_path,
        "org.freedesktop.UPower.Device",
        "ChargeThresholdEnabled",
    )?;
    let supported = read_busctl_bool(
        &object_path,
        "org.freedesktop.UPower.Device",
        "ChargeThresholdSupported",
    )?;

    if supported {
        Ok(Some(UpowerThresholdStatus {
            start_percent: start as u8,
            end_percent: end as u8,
            enabled,
        }))
    } else {
        Ok(None)
    }
}

fn battery_threshold_paths(battery_dir: &Path) -> (PathBuf, PathBuf) {
    (
        battery_dir.join("charge_control_start_threshold"),
        battery_dir.join("charge_control_end_threshold"),
    )
}

fn validate_thresholds(start_percent: u8, end_percent: u8) -> Result<(), PowerServiceError> {
    if end_percent > 100 {
        return Err(PowerServiceError::Parse {
            context: "battery care",
            details: "charge end threshold must be 100 or below".to_string(),
        });
    }
    if start_percent >= end_percent {
        return Err(PowerServiceError::Parse {
            context: "battery care",
            details: "charge start threshold must be lower than the end threshold".to_string(),
        });
    }
    Ok(())
}

fn verify_threshold_configuration(
    battery_device: Option<&str>,
    start_percent: u8,
    end_percent: u8,
    enabled: bool,
) -> Result<(), PowerServiceError> {
    let battery_dir = battery_device
        .and_then(upower_device_sysfs_name)
        .map(|name| PathBuf::from("/sys/class/power_supply").join(name))
        .or_else(|| active_battery_sysfs_dir().ok())
        .ok_or_else(|| PowerServiceError::Parse {
            context: "battery care",
            details: "no battery directory available for verification".to_string(),
        })?;

    let applied =
        read_battery_thresholds(&battery_dir)?.ok_or_else(|| PowerServiceError::Parse {
            context: "battery care",
            details: "threshold support disappeared during verification".to_string(),
        })?;

    if applied.start_percent != start_percent || applied.end_percent != end_percent {
        return Err(PowerServiceError::Parse {
            context: "battery care",
            details: format!(
                "threshold verification failed: expected {start_percent}/{end_percent}, got {}/{}",
                applied.start_percent, applied.end_percent
            ),
        });
    }

    if applied.enabled != enabled {
        return Err(PowerServiceError::Parse {
            context: "battery care",
            details: format!(
                "threshold enablement verification failed: expected {enabled}, got {}",
                applied.enabled
            ),
        });
    }

    Ok(())
}

fn verify_sysfs_threshold_values(
    battery_dir: &Path,
    start_percent: u8,
    end_percent: u8,
) -> Result<(), PowerServiceError> {
    let applied_start =
        read_sysfs_u8(battery_dir, "charge_control_start_threshold")?.ok_or_else(|| {
            PowerServiceError::Parse {
                context: "battery care",
                details: "start threshold disappeared during verification".to_string(),
            }
        })?;
    let applied_end =
        read_sysfs_u8(battery_dir, "charge_control_end_threshold")?.ok_or_else(|| {
            PowerServiceError::Parse {
                context: "battery care",
                details: "end threshold disappeared during verification".to_string(),
            }
        })?;

    if applied_start == start_percent && applied_end == end_percent {
        Ok(())
    } else {
        Err(PowerServiceError::Parse {
            context: "battery care",
            details: format!(
                "threshold verification failed: expected {start_percent}/{end_percent}, got {}/{}",
                applied_start, applied_end
            ),
        })
    }
}

fn can_write_thresholds_directly(start_path: &Path, end_path: &Path) -> bool {
    can_open_for_write(start_path) && can_open_for_write(end_path)
}

fn can_open_for_write(path: &Path) -> bool {
    OpenOptions::new().write(true).open(path).is_ok()
}

fn write_threshold_value(path: &Path, value: u8) -> Result<(), PowerServiceError> {
    fs::write(path, value.to_string()).map_err(|err| match err.kind() {
        std::io::ErrorKind::PermissionDenied => PowerServiceError::PermissionDenied {
            context: "battery care",
            details: format!("permission denied writing {}", path.display()),
        },
        _ => PowerServiceError::Parse {
            context: "battery care",
            details: format!("could not write {}: {}", path.display(), err),
        },
    })
}

fn write_thresholds_with_password(
    start_path: &Path,
    end_path: &Path,
    start_percent: u8,
    end_percent: u8,
    password: &str,
) -> Result<(), PowerServiceError> {
    let script = format!(
        "printf '%s' '{start_percent}' > '{}' && printf '%s' '{end_percent}' > '{}'",
        start_path.display(),
        end_path.display()
    );

    let (code, log) = run_sudo_command_with_password(
        &["sh", "-c", script.as_str()],
        password,
        "apply battery charge thresholds",
        true,
    )
    .map_err(|err| PowerServiceError::CommandFailed {
        command: "sudo",
        stderr: err.to_string(),
    })?;

    if code == 0 {
        Ok(())
    } else {
        Err(PowerServiceError::CommandFailed {
            command: "sudo",
            stderr: log,
        })
    }
}

fn set_upower_threshold_enabled(
    battery_device: &str,
    enabled: bool,
) -> Result<(), PowerServiceError> {
    let output = Command::new("gdbus")
        .args([
            "call",
            "--system",
            "--dest",
            "org.freedesktop.UPower",
            "--object-path",
            battery_device,
            "--method",
            "org.freedesktop.UPower.Device.EnableChargeThreshold",
            if enabled { "true" } else { "false" },
        ])
        .output()
        .map_err(|err| PowerServiceError::CommandFailed {
            command: "gdbus",
            stderr: err.to_string(),
        })?;

    if output.status.success() {
        Ok(())
    } else {
        Err(PowerServiceError::PermissionDenied {
            context: "battery care",
            details: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        })
    }
}

fn set_upower_threshold_enabled_with_password(
    battery_device: &str,
    enabled: bool,
    password: &str,
) -> Result<(), PowerServiceError> {
    let (code, log) = run_sudo_command_with_password(
        &[
            "gdbus",
            "call",
            "--system",
            "--dest",
            "org.freedesktop.UPower",
            "--object-path",
            battery_device,
            "--method",
            "org.freedesktop.UPower.Device.EnableChargeThreshold",
            if enabled { "true" } else { "false" },
        ],
        password,
        "set battery care enablement",
        true,
    )
    .map_err(|err| PowerServiceError::CommandFailed {
        command: "sudo",
        stderr: err.to_string(),
    })?;

    if code == 0 {
        Ok(())
    } else {
        Err(PowerServiceError::CommandFailed {
            command: "sudo",
            stderr: log,
        })
    }
}

fn refresh_upower_device(battery_device: &str) -> Result<(), PowerServiceError> {
    let output = Command::new("gdbus")
        .args([
            "call",
            "--system",
            "--dest",
            "org.freedesktop.UPower",
            "--object-path",
            battery_device,
            "--method",
            "org.freedesktop.UPower.Device.Refresh",
        ])
        .output()
        .map_err(|err| PowerServiceError::CommandFailed {
            command: "gdbus",
            stderr: err.to_string(),
        })?;

    if output.status.success() {
        Ok(())
    } else {
        Err(PowerServiceError::CommandFailed {
            command: "gdbus",
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        })
    }
}

fn refresh_upower_device_with_password(
    battery_device: &str,
    password: &str,
) -> Result<(), PowerServiceError> {
    let (code, log) = run_sudo_command_with_password(
        &[
            "gdbus",
            "call",
            "--system",
            "--dest",
            "org.freedesktop.UPower",
            "--object-path",
            battery_device,
            "--method",
            "org.freedesktop.UPower.Device.Refresh",
        ],
        password,
        "refresh battery device state",
        true,
    )
    .map_err(|err| PowerServiceError::CommandFailed {
        command: "sudo",
        stderr: err.to_string(),
    })?;

    if code == 0 {
        Ok(())
    } else {
        Err(PowerServiceError::CommandFailed {
            command: "sudo",
            stderr: log,
        })
    }
}

fn read_busctl_u32(
    object_path: &str,
    interface: &str,
    property: &str,
) -> Result<u32, PowerServiceError> {
    let output = run_command(
        "busctl",
        &[
            "--system",
            "get-property",
            "org.freedesktop.UPower",
            object_path,
            interface,
            property,
        ],
    )?;
    let value = output
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| PowerServiceError::Parse {
            context: "busctl",
            details: format!("missing value for property {property}"),
        })?;
    value
        .parse::<u32>()
        .map_err(|err| PowerServiceError::Parse {
            context: "busctl",
            details: format!("{property}: {err}"),
        })
}

fn read_busctl_bool(
    object_path: &str,
    interface: &str,
    property: &str,
) -> Result<bool, PowerServiceError> {
    let output = run_command(
        "busctl",
        &[
            "--system",
            "get-property",
            "org.freedesktop.UPower",
            object_path,
            interface,
            property,
        ],
    )?;
    let value = output
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| PowerServiceError::Parse {
            context: "busctl",
            details: format!("missing value for property {property}"),
        })?;
    parse_optional_bool(value).ok_or_else(|| PowerServiceError::Parse {
        context: "busctl",
        details: format!("unexpected bool value for {property}: {value}"),
    })
}

fn read_battery_health(battery_dir: &Path) -> Result<Option<BatteryHealthInfo>, PowerServiceError> {
    let health = read_sysfs_string(battery_dir, "health")?;
    let cycle_count = read_sysfs_u32(battery_dir, "cycle_count")?;
    let capacity_level = read_sysfs_string(battery_dir, "capacity_level")?;
    let technology = read_sysfs_string(battery_dir, "technology")?;
    let manufacturer = read_sysfs_string(battery_dir, "manufacturer")?;
    let model_name = read_sysfs_string(battery_dir, "model_name")?;

    if health.is_none()
        && cycle_count.is_none()
        && capacity_level.is_none()
        && technology.is_none()
        && manufacturer.is_none()
        && model_name.is_none()
    {
        return Ok(None);
    }

    Ok(Some(BatteryHealthInfo {
        health,
        cycle_count,
        capacity_level,
        technology,
        manufacturer,
        model_name,
    }))
}

fn read_sysfs_string(dir: &Path, name: &'static str) -> Result<Option<String>, PowerServiceError> {
    let path = dir.join(name);
    match fs::read_to_string(&path) {
        Ok(contents) => {
            let value = contents.trim().to_string();
            if value.is_empty() {
                Ok(None)
            } else {
                Ok(Some(value))
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(PowerServiceError::Parse {
            context: "power sysfs",
            details: format!("{}: {}", path.display(), err),
        }),
    }
}

fn read_sysfs_u8(dir: &Path, name: &'static str) -> Result<Option<u8>, PowerServiceError> {
    read_sysfs_string(dir, name)?
        .map(|value| {
            value.parse::<u8>().map_err(|err| PowerServiceError::Parse {
                context: "power sysfs",
                details: format!("{name}: {err}"),
            })
        })
        .transpose()
}

fn read_sysfs_u32(dir: &Path, name: &'static str) -> Result<Option<u32>, PowerServiceError> {
    read_sysfs_string(dir, name)?
        .map(|value| {
            value
                .parse::<u32>()
                .map_err(|err| PowerServiceError::Parse {
                    context: "power sysfs",
                    details: format!("{name}: {err}"),
                })
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_available_profiles() {
        let output = r#"
* performance:
    CpuDriver:    intel_pstate

  balanced:
    CpuDriver:    intel_pstate

  power-saver:
    CpuDriver:    intel_pstate
"#;

        let parsed = parse_available_profiles(output).expect("profiles should parse");
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].profile, PowerProfile::Performance);
        assert!(parsed[0].is_active);
        assert_eq!(parsed[1].profile, PowerProfile::Balanced);
        assert!(!parsed[1].is_active);
        assert_eq!(parsed[2].profile, PowerProfile::PowerSaver);
    }

    #[test]
    fn parses_battery_info() {
        let output = r#"
  battery
    present:             yes
    state:               fully-charged
    time to empty:       151.2 days
    percentage:          100%
"#;

        let battery = parse_battery_info(output)
            .expect("battery should parse")
            .expect("battery should be present");
        assert_eq!(battery.state, BatteryState::FullyCharged);
        assert_eq!(battery.percentage, Some(100.0));
        assert_eq!(
            battery.time_remaining,
            Some(Duration::from_secs(13_063_680))
        );
    }

    #[test]
    fn parses_line_power_state() {
        let output = r#"
  line-power
    online:              yes
"#;

        assert_eq!(parse_line_power_online(output).unwrap(), Some(true));
    }

    #[test]
    fn parses_current_profile() {
        let current = parse_current_profile("performance\n").unwrap();
        assert_eq!(current, Some(PowerProfile::Performance));
    }

    #[test]
    fn handles_missing_battery_as_none() {
        let output = r#"
  battery
    present:             no
"#;

        assert_eq!(parse_battery_info(output).unwrap(), None);
    }

    #[test]
    fn parses_profile_actions() {
        let output = r#"
Name: trickle_charge
Description: Configure power supply to trickle charge
Enabled: True

Name: amdgpu_panel_power
Description: Panel Power Savings (may affect color quality)
Enabled: False
"#;

        let actions = parse_profile_actions(output).expect("actions should parse");
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].name, "trickle_charge");
        assert!(actions[0].is_enabled);
        assert_eq!(actions[1].name, "amdgpu_panel_power");
        assert!(!actions[1].is_enabled);
    }

    #[test]
    fn parses_battery_aware_support() {
        let output = "Dynamic changes from charger and battery events: True\n";
        assert_eq!(parse_battery_aware_support(output).unwrap(), Some(true));
    }

    #[test]
    fn recognizes_upower_power_device_paths() {
        assert!(is_upower_power_device_path(
            "/org/freedesktop/UPower/devices/battery_BAT0"
        ));
        assert!(is_upower_power_device_path(
            "/org/freedesktop/UPower/devices/line_power_AC"
        ));
        assert!(!is_upower_power_device_path("/org/freedesktop/UPower"));
        assert!(!is_upower_power_device_path(
            "/org/freedesktop/UPower/devices/DisplayDevice"
        ));
    }

    #[test]
    fn rejects_invalid_threshold_order() {
        let err = validate_thresholds(85, 80).expect_err("thresholds should be invalid");
        assert!(err
            .to_string()
            .contains("charge start threshold must be lower"));
    }
}
