//! Time, locale, and region discovery for Settings.
//!
//! Timezone is the first interactive control. Locale, keyboard, and time-sync
//! settings intentionally remain read-only until their privilege and distro
//! contracts are explicit.

use std::{
    collections::BTreeMap,
    env, fs,
    process::{Command, Stdio},
};

use crate::services::commands::run_sudo_command_with_password;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TimeRegionState {
    pub timedate: TimedateInfo,
    pub locale: LocaleInfo,
    pub keyboard: KeyboardInfo,
    pub sources: Vec<InfoSource>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TimedateInfo {
    pub timezone: Option<String>,
    pub local_time: Option<String>,
    pub universal_time: Option<String>,
    pub rtc_time: Option<String>,
    pub system_clock_synchronized: Option<String>,
    pub ntp_service: Option<String>,
    pub rtc_in_local_tz: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LocaleInfo {
    pub lang: Option<String>,
    pub language: Option<String>,
    pub lc_time: Option<String>,
    pub lc_numeric: Option<String>,
    pub lc_monetary: Option<String>,
    pub lc_measurement: Option<String>,
    pub locale_conf_lang: Option<String>,
    pub default_locale_lang: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeyboardInfo {
    pub vc_keymap: Option<String>,
    pub x11_layout: Option<String>,
    pub x11_model: Option<String>,
    pub x11_variant: Option<String>,
    pub x11_options: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfoSource {
    pub name: &'static str,
    pub available: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeRegionError {
    CommandFailed {
        command: &'static str,
        message: &'static str,
    },
    AuthenticationFailed,
    InvalidTimezone(String),
    PermissionDenied,
    TimeSyncUnavailable,
}

impl std::fmt::Display for TimeRegionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CommandFailed { command, message } => {
                write!(f, "{command} failed: {message}")
            }
            Self::AuthenticationFailed => write!(f, "authentication failed"),
            Self::InvalidTimezone(zone) => write!(f, "{zone} is not a valid timezone"),
            Self::PermissionDenied => write!(f, "administrator permission is required"),
            Self::TimeSyncUnavailable => write!(f, "time sync service is unavailable"),
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct TimeRegionService;

impl TimeRegionService {
    pub fn new() -> Self {
        Self
    }

    pub fn read_state(&self) -> TimeRegionState {
        let mut state = TimeRegionState::default();

        match run_command("timedatectl", &[]) {
            Ok(output) => {
                state.timedate = parse_timedatectl(&output);
                state.sources.push(InfoSource {
                    name: "timedatectl",
                    available: true,
                    detail: "time and timezone data loaded".to_string(),
                });
            }
            Err(detail) => state.sources.push(InfoSource {
                name: "timedatectl",
                available: false,
                detail,
            }),
        }

        match run_command("localectl", &[]) {
            Ok(output) => {
                apply_localectl(&output, &mut state.locale, &mut state.keyboard);
                state.sources.push(InfoSource {
                    name: "localectl",
                    available: true,
                    detail: "locale and keyboard data loaded".to_string(),
                });
            }
            Err(detail) => state.sources.push(InfoSource {
                name: "localectl",
                available: false,
                detail,
            }),
        }

        apply_env_locale(&mut state.locale);
        apply_locale_file(
            "/etc/locale.conf",
            "locale.conf",
            |value| state.locale.locale_conf_lang = Some(value),
            &mut state.sources,
        );
        apply_locale_file(
            "/etc/default/locale",
            "default locale",
            |value| state.locale.default_locale_lang = Some(value),
            &mut state.sources,
        );
        apply_timezone_file(&mut state);

        state
    }

    pub fn list_timezones(&self) -> Result<Vec<String>, TimeRegionError> {
        let output = run_command("timedatectl", &["list-timezones"]).map_err(|stderr| {
            TimeRegionError::CommandFailed {
                command: "timedatectl",
                message: leak_free_command_message(&stderr),
            }
        })?;
        Ok(parse_timezone_list(&output))
    }

    pub fn set_timezone(&self, zone: &str) -> Result<(), TimeRegionError> {
        self.validate_timezone(zone)?;
        let output = Command::new("timedatectl")
            .args(["--no-ask-password", "set-timezone", zone])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|err| TimeRegionError::CommandFailed {
                command: "timedatectl",
                message: leak_free_command_message(&err.to_string()),
            })?;

        if output.status.success() {
            return Ok(());
        }

        let stderr = command_stderr(&output);
        classify_command_failure("timedatectl", &stderr)
    }

    pub fn set_timezone_with_password(
        &self,
        zone: &str,
        password: &str,
    ) -> Result<(), TimeRegionError> {
        self.validate_timezone(zone)?;
        let (code, log) = run_sudo_command_with_password(
            &["timedatectl", "set-timezone", zone],
            password,
            "set timezone",
            true,
        )
        .map_err(|err| TimeRegionError::CommandFailed {
            command: "sudo",
            message: leak_free_command_message(&err.to_string()),
        })?;

        if code == 0 {
            Ok(())
        } else {
            classify_command_failure("sudo", &log)
        }
    }

    pub fn set_ntp_enabled(&self, enabled: bool) -> Result<(), TimeRegionError> {
        let value = ntp_bool_arg(enabled);
        let output = Command::new("timedatectl")
            .args(["--no-ask-password", "set-ntp", value])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|err| TimeRegionError::CommandFailed {
                command: "timedatectl",
                message: leak_free_command_message(&err.to_string()),
            })?;

        classify_timedatectl_mutation_result(output, "timedatectl")
    }

    pub fn set_ntp_enabled_with_password(
        &self,
        enabled: bool,
        password: &str,
    ) -> Result<(), TimeRegionError> {
        let value = ntp_bool_arg(enabled);
        let (code, log) = run_sudo_command_with_password(
            &["timedatectl", "set-ntp", value],
            password,
            "set time sync",
            true,
        )
        .map_err(|err| TimeRegionError::CommandFailed {
            command: "sudo",
            message: leak_free_command_message(&err.to_string()),
        })?;

        if code == 0 {
            Ok(())
        } else {
            classify_command_failure("sudo", &log)
        }
    }

    fn validate_timezone(&self, zone: &str) -> Result<(), TimeRegionError> {
        let zone = zone.trim();
        if zone.is_empty() {
            return Err(TimeRegionError::InvalidTimezone(zone.to_string()));
        }
        let zones = self.list_timezones()?;
        if zones.iter().any(|candidate| candidate == zone) {
            Ok(())
        } else {
            Err(TimeRegionError::InvalidTimezone(zone.to_string()))
        }
    }
}

fn ntp_bool_arg(enabled: bool) -> &'static str {
    if enabled {
        "true"
    } else {
        "false"
    }
}

fn run_command(command: &'static str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(command)
        .args(args)
        .output()
        .map_err(|err| err.to_string())?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if stderr.is_empty() {
            Err(format!("{command} exited with {}", output.status))
        } else {
            Err(stderr)
        }
    }
}

fn parse_timedatectl(output: &str) -> TimedateInfo {
    TimedateInfo {
        timezone: parse_colon_field(output, "Time zone"),
        local_time: parse_colon_field(output, "Local time"),
        universal_time: parse_colon_field(output, "Universal time"),
        rtc_time: parse_colon_field(output, "RTC time"),
        system_clock_synchronized: parse_colon_field(output, "System clock synchronized"),
        ntp_service: parse_colon_field(output, "NTP service"),
        rtc_in_local_tz: parse_colon_field(output, "RTC in local TZ"),
    }
}

fn apply_localectl(output: &str, locale: &mut LocaleInfo, keyboard: &mut KeyboardInfo) {
    let mut system_locale = BTreeMap::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(value) = trimmed.strip_prefix("System Locale:") {
            collect_locale_assignment(value.trim(), &mut system_locale);
            continue;
        }
        if let Some((key, value)) = trimmed.split_once('=') {
            if key.starts_with("LC_") || key == "LANG" || key == "LANGUAGE" {
                system_locale.insert(key.trim().to_string(), unquote_locale_value(value.trim()));
                continue;
            }
        }
        if let Some(value) = trimmed.strip_prefix("VC Keymap:") {
            keyboard.vc_keymap = non_empty(value);
        } else if let Some(value) = trimmed.strip_prefix("X11 Layout:") {
            keyboard.x11_layout = non_empty(value);
        } else if let Some(value) = trimmed.strip_prefix("X11 Model:") {
            keyboard.x11_model = non_empty(value);
        } else if let Some(value) = trimmed.strip_prefix("X11 Variant:") {
            keyboard.x11_variant = non_empty(value);
        } else if let Some(value) = trimmed.strip_prefix("X11 Options:") {
            keyboard.x11_options = non_empty(value);
        }
    }

    apply_locale_map(locale, &system_locale);
}

fn apply_env_locale(locale: &mut LocaleInfo) {
    let mut values = BTreeMap::new();
    for key in [
        "LANG",
        "LANGUAGE",
        "LC_TIME",
        "LC_NUMERIC",
        "LC_MONETARY",
        "LC_MEASUREMENT",
    ] {
        if let Ok(value) = env::var(key) {
            if !value.trim().is_empty() {
                values.insert(key.to_string(), value);
            }
        }
    }
    apply_locale_map(locale, &values);
}

fn apply_locale_file<F>(
    path: &str,
    source_label: &'static str,
    mut apply_lang: F,
    sources: &mut Vec<InfoSource>,
) where
    F: FnMut(String),
{
    match fs::read_to_string(path) {
        Ok(contents) => {
            if let Some(lang) = parse_locale_assignments(&contents).remove("LANG") {
                apply_lang(lang);
            }
            sources.push(InfoSource {
                name: source_label,
                available: true,
                detail: format!("{path} read"),
            });
        }
        Err(err) => sources.push(InfoSource {
            name: source_label,
            available: false,
            detail: err.to_string(),
        }),
    }
}

fn apply_timezone_file(state: &mut TimeRegionState) {
    match fs::read_to_string("/etc/timezone") {
        Ok(contents) => {
            if state.timedate.timezone.is_none() {
                state.timedate.timezone = non_empty(contents.trim());
            }
            state.sources.push(InfoSource {
                name: "timezone file",
                available: true,
                detail: "/etc/timezone read".to_string(),
            });
        }
        Err(err) => state.sources.push(InfoSource {
            name: "timezone file",
            available: false,
            detail: err.to_string(),
        }),
    }
}

fn parse_locale_assignments(contents: &str) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        collect_locale_assignment(trimmed, &mut values);
    }
    values
}

fn collect_locale_assignment(raw: &str, values: &mut BTreeMap<String, String>) {
    let Some((key, value)) = raw.split_once('=') else {
        return;
    };
    let key = key.trim();
    if key.is_empty() {
        return;
    }
    let value = unquote_locale_value(value.trim());
    if !value.is_empty() {
        values.insert(key.to_string(), value);
    }
}

fn apply_locale_map(locale: &mut LocaleInfo, values: &BTreeMap<String, String>) {
    if locale.lang.is_none() {
        locale.lang = values.get("LANG").cloned();
    }
    if locale.language.is_none() {
        locale.language = values.get("LANGUAGE").cloned();
    }
    if locale.lc_time.is_none() {
        locale.lc_time = values.get("LC_TIME").cloned();
    }
    if locale.lc_numeric.is_none() {
        locale.lc_numeric = values.get("LC_NUMERIC").cloned();
    }
    if locale.lc_monetary.is_none() {
        locale.lc_monetary = values.get("LC_MONETARY").cloned();
    }
    if locale.lc_measurement.is_none() {
        locale.lc_measurement = values.get("LC_MEASUREMENT").cloned();
    }
}

fn parse_colon_field(output: &str, key: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let trimmed = line.trim();
        let (left, right) = trimmed.split_once(':')?;
        if left.trim() == key {
            non_empty(right)
        } else {
            None
        }
    })
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn unquote_locale_value(value: &str) -> String {
    value
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .to_string()
}

fn parse_timezone_list(output: &str) -> Vec<String> {
    let mut zones = output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    zones.sort();
    zones.dedup();
    zones
}

fn command_stderr(output: &std::process::Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if stderr.is_empty() {
        format!("exited with {}", output.status)
    } else {
        stderr
    }
}

fn classify_timedatectl_mutation_result(
    output: std::process::Output,
    command: &'static str,
) -> Result<(), TimeRegionError> {
    if output.status.success() {
        return Ok(());
    }
    let stderr = command_stderr(&output);
    classify_command_failure(command, &stderr)
}

fn classify_command_failure(command: &'static str, output: &str) -> Result<(), TimeRegionError> {
    if looks_like_permission_error(output) {
        Err(TimeRegionError::PermissionDenied)
    } else if looks_like_auth_failure(output) {
        Err(TimeRegionError::AuthenticationFailed)
    } else if looks_like_time_sync_unavailable(output) {
        Err(TimeRegionError::TimeSyncUnavailable)
    } else {
        Err(TimeRegionError::CommandFailed {
            command,
            message: leak_free_command_message(output),
        })
    }
}

fn looks_like_permission_error(stderr: &str) -> bool {
    let lower = stderr.to_lowercase();
    lower.contains("permission")
        || lower.contains("authentication")
        || lower.contains("authorization")
        || lower.contains("polkit")
        || lower.contains("interactive authentication required")
}

fn looks_like_auth_failure(output: &str) -> bool {
    let lower = output.to_lowercase();
    lower.contains("pam_authenticate failed")
        || lower.contains("sorry, try again")
        || lower.contains("incorrect password")
        || lower.contains("authentication failure")
        || lower.contains("authentication failed")
}

fn looks_like_time_sync_unavailable(output: &str) -> bool {
    let lower = output.to_lowercase();
    (lower.contains("ntp") || lower.contains("time sync") || lower.contains("timesync"))
        && (lower.contains("not supported")
            || lower.contains("not available")
            || lower.contains("unavailable")
            || lower.contains("no such")
            || lower.contains("no ntp")
            || lower.contains("no service")
            || lower.contains("not provided by any .service"))
}

fn leak_free_command_message(raw: &str) -> &'static str {
    let lower = raw.to_lowercase();
    if looks_like_auth_failure(&lower) {
        "authentication failed"
    } else if looks_like_permission_error(&lower) {
        "administrator permission is required"
    } else if looks_like_time_sync_unavailable(&lower) {
        "time sync service is unavailable"
    } else if lower.contains("not found") || lower.contains("no such file") {
        "required system command is unavailable"
    } else {
        "system command failed"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_timedatectl_output() {
        let output = "\
               Local time: Sun 2026-05-10 12:30:00 UTC
           Universal time: Sun 2026-05-10 12:30:00 UTC
                 RTC time: Sun 2026-05-10 12:29:59
                Time zone: Etc/UTC (UTC, +0000)
System clock synchronized: yes
              NTP service: active
          RTC in local TZ: no
";

        let info = parse_timedatectl(output);
        assert_eq!(info.timezone.as_deref(), Some("Etc/UTC (UTC, +0000)"));
        assert_eq!(info.ntp_service.as_deref(), Some("active"));
        assert_eq!(info.system_clock_synchronized.as_deref(), Some("yes"));
    }

    #[test]
    fn parses_localectl_output() {
        let output = "\
System Locale: LANG=en_US.UTF-8
    VC Keymap: us
   X11 Layout: us
    X11 Model: pc105
";
        let mut locale = LocaleInfo::default();
        let mut keyboard = KeyboardInfo::default();

        apply_localectl(output, &mut locale, &mut keyboard);

        assert_eq!(locale.lang.as_deref(), Some("en_US.UTF-8"));
        assert_eq!(keyboard.vc_keymap.as_deref(), Some("us"));
        assert_eq!(keyboard.x11_layout.as_deref(), Some("us"));
    }

    #[test]
    fn parses_locale_assignments() {
        let values = parse_locale_assignments(
            r#"
# comment
LANG="en_US.UTF-8"
LC_TIME=en_GB.UTF-8
"#,
        );

        assert_eq!(values.get("LANG").map(String::as_str), Some("en_US.UTF-8"));
        assert_eq!(
            values.get("LC_TIME").map(String::as_str),
            Some("en_GB.UTF-8")
        );
    }

    #[test]
    fn parses_timezone_list_sorted_and_deduped() {
        let zones = parse_timezone_list(
            r#"
America/New_York
Etc/UTC
America/New_York

Europe/London
"#,
        );

        assert_eq!(
            zones,
            vec![
                "America/New_York".to_string(),
                "Etc/UTC".to_string(),
                "Europe/London".to_string()
            ]
        );
    }

    #[test]
    fn command_messages_are_sanitized_for_auth_output() {
        assert_eq!(
            leak_free_command_message(
                "AUTHENTICATING FOR org.freedesktop.timedate1.set-timezone\npam_authenticate failed"
            ),
            "authentication failed"
        );
        assert_eq!(
            leak_free_command_message("Authentication is required to set the system timezone"),
            "administrator permission is required"
        );
    }

    #[test]
    fn command_messages_classify_time_sync_unavailable() {
        assert!(looks_like_time_sync_unavailable(
            "Failed to set NTP: NTP not supported"
        ));
        assert_eq!(
            leak_free_command_message("Failed to set NTP: NTP not supported"),
            "time sync service is unavailable"
        );
    }
}
