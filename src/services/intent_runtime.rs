//! Intent runtime execution for App Shortcuts.
//!
//! This runtime resolves a saved intent preference into a real desktop target
//! and launches it. Compositor integration remains a later phase; Wayfire
//! should eventually call this runtime command instead of binding directly to
//! raw desktop Exec strings.

use std::{
    fmt, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::services::{
    intent_launcher::{intent_definition, AppIntentDefinition},
    intent_prefs::{IntentPrefsService, SavedIntentTarget},
};

#[derive(Debug)]
pub enum IntentRuntimeError {
    UnknownIntent(String),
    NoPreferredAppConfigured {
        intent: &'static str,
    },
    UnsupportedTargetType {
        intent: &'static str,
        target_type: String,
    },
    SavedAppMissing {
        desktop_path: PathBuf,
    },
    InvalidDesktopFile {
        desktop_path: PathBuf,
        reason: String,
    },
    InvalidExec {
        desktop_path: PathBuf,
        reason: String,
    },
    LaunchFailed {
        command: String,
        reason: String,
    },
}

impl fmt::Display for IntentRuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownIntent(intent) => write!(f, "Unknown shortcut intent `{intent}`."),
            Self::NoPreferredAppConfigured { intent } => {
                write!(f, "No preferred app is configured for `{intent}`.")
            }
            Self::UnsupportedTargetType {
                intent,
                target_type,
            } => write!(
                f,
                "Shortcut intent `{intent}` uses unsupported target type `{target_type}`."
            ),
            Self::SavedAppMissing { desktop_path } => write!(
                f,
                "Saved shortcut desktop file is missing: {}",
                desktop_path.display()
            ),
            Self::InvalidDesktopFile {
                desktop_path,
                reason,
            } => write!(
                f,
                "Could not read desktop launcher {}: {reason}",
                desktop_path.display()
            ),
            Self::InvalidExec {
                desktop_path,
                reason,
            } => write!(
                f,
                "Could not resolve Exec from {}: {reason}",
                desktop_path.display()
            ),
            Self::LaunchFailed { command, reason } => {
                write!(f, "Could not launch `{command}`: {reason}")
            }
        }
    }
}

impl std::error::Error for IntentRuntimeError {}

pub fn launch_intent(intent_id: &str) -> Result<(), IntentRuntimeError> {
    let prefs_service = IntentPrefsService;
    let path = prefs_service.config_path();
    launch_intent_at_path(intent_id, &path, spawn_command)
}

fn launch_intent_at_path(
    intent_id: &str,
    prefs_path: &Path,
    launcher: impl FnOnce(&str, &[String]) -> Result<(), String>,
) -> Result<(), IntentRuntimeError> {
    let definition = parse_intent_id(intent_id)
        .ok_or_else(|| IntentRuntimeError::UnknownIntent(intent_id.to_string()))?;
    let stable_id = definition.stable_id;
    let saved =
        IntentPrefsService::load_saved_target_at_path(prefs_path, stable_id).map_err(|reason| {
            IntentRuntimeError::InvalidDesktopFile {
                desktop_path: prefs_path.to_path_buf(),
                reason,
            }
        })?;

    let desktop_path = match saved {
        None => {
            return Err(IntentRuntimeError::NoPreferredAppConfigured { intent: stable_id });
        }
        Some(SavedIntentTarget::Desktop { desktop_path }) => desktop_path,
        Some(SavedIntentTarget::Unsupported { target_type, .. }) => {
            return Err(IntentRuntimeError::UnsupportedTargetType {
                intent: stable_id,
                target_type,
            });
        }
    };

    if !desktop_path.exists() {
        return Err(IntentRuntimeError::SavedAppMissing { desktop_path });
    }

    let exec = read_desktop_exec(&desktop_path)?;
    let parts = sanitize_exec_tokens(&exec, &desktop_path)?;
    let (program, args) = parts
        .split_first()
        .ok_or_else(|| IntentRuntimeError::InvalidExec {
            desktop_path: desktop_path.clone(),
            reason: "Exec field resolves to an empty command.".to_string(),
        })?;

    launcher(program, args).map_err(|reason| IntentRuntimeError::LaunchFailed {
        command: program.clone(),
        reason,
    })
}

fn parse_intent_id(input: &str) -> Option<AppIntentDefinition> {
    intent_definition(input)
}

fn read_desktop_exec(path: &Path) -> Result<String, IntentRuntimeError> {
    let data = fs::read_to_string(path).map_err(|err| IntentRuntimeError::InvalidDesktopFile {
        desktop_path: path.to_path_buf(),
        reason: err.to_string(),
    })?;
    let mut in_entry = false;
    for line in data.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_entry = trimmed == "[Desktop Entry]";
            continue;
        }
        if !in_entry || trimmed.starts_with('#') {
            continue;
        }
        if let Some(exec) = trimmed.strip_prefix("Exec=") {
            return Ok(exec.trim().to_string());
        }
    }

    Err(IntentRuntimeError::InvalidExec {
        desktop_path: path.to_path_buf(),
        reason: "Desktop entry has no Exec field.".to_string(),
    })
}

fn sanitize_exec_tokens(
    exec: &str,
    desktop_path: &Path,
) -> Result<Vec<String>, IntentRuntimeError> {
    let tokens = split_exec(exec).map_err(|reason| IntentRuntimeError::InvalidExec {
        desktop_path: desktop_path.to_path_buf(),
        reason,
    })?;
    let mut cleaned = Vec::new();
    let mut index = 0usize;

    while index < tokens.len() {
        let token = &tokens[index];
        if is_flatpak_file_forwarding_wrapper(token)
            && index + 2 < tokens.len()
            && is_removable_field_code(&tokens[index + 1])
            && tokens[index + 2] == "@@"
        {
            index += 3;
            continue;
        }
        if token == "@@" && cleaned.last().is_some_and(|last: &String| last == "@@") {
            index += 1;
            continue;
        }

        let replaced = replace_field_codes(token);
        if !replaced.is_empty() {
            cleaned.push(replaced);
        }
        index += 1;
    }

    Ok(cleaned)
}

fn split_exec(exec: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut chars = exec.chars().peekable();
    let mut quote: Option<char> = None;

    while let Some(ch) = chars.next() {
        match quote {
            Some(delim) if ch == delim => {
                quote = None;
            }
            Some(delim) if ch == '\\' && delim != '\'' => {
                let next = chars
                    .next()
                    .ok_or_else(|| "Exec field ends with a dangling escape.".to_string())?;
                current.push(next);
            }
            Some(_) => current.push(ch),
            None if ch.is_whitespace() => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            None if ch == '\'' || ch == '"' => {
                quote = Some(ch);
            }
            None if ch == '\\' => {
                let next = chars
                    .next()
                    .ok_or_else(|| "Exec field ends with a dangling escape.".to_string())?;
                current.push(next);
            }
            None => current.push(ch),
        }
    }

    if quote.is_some() {
        return Err("Exec field contains an unclosed quoted string.".to_string());
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    Ok(tokens)
}

fn replace_field_codes(token: &str) -> String {
    let mut out = String::new();
    let mut chars = token.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch != '%' {
            out.push(ch);
            continue;
        }

        match chars.next() {
            Some('%') => out.push('%'),
            Some(code) if is_supported_field_code(code) => {}
            Some(other) => {
                out.push('%');
                out.push(other);
            }
            None => out.push('%'),
        }
    }

    out.trim().to_string()
}

fn is_supported_field_code(code: char) -> bool {
    matches!(code, 'u' | 'U' | 'f' | 'F' | 'i' | 'c' | 'k')
}

fn is_removable_field_code(token: &str) -> bool {
    matches!(token, "%u" | "%U" | "%f" | "%F" | "%i" | "%c" | "%k")
}

fn is_flatpak_file_forwarding_wrapper(token: &str) -> bool {
    matches!(token, "@@" | "@@u" | "@@U" | "@@f" | "@@F")
}

fn spawn_command(program: &str, args: &[String]) -> Result<(), String> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::intent_prefs::IntentPrefsService;
    use std::io::Write;
    use tempfile::tempdir;

    fn write_desktop_file(path: &Path, exec: &str) {
        let mut file = fs::File::create(path).unwrap();
        writeln!(
            file,
            "[Desktop Entry]\nType=Application\nName=Test\nExec={exec}\n"
        )
        .unwrap();
    }

    #[test]
    fn strips_supported_exec_field_codes_without_shelling() {
        let desktop = Path::new("/tmp/test.desktop");
        let tokens = sanitize_exec_tokens(
            r#"/usr/bin/flatpak run --command=brave --file-forwarding com.brave.Browser @@u %U @@ --name=%c --icon %i"#,
            desktop,
        )
        .unwrap();
        assert_eq!(
            tokens,
            vec![
                "/usr/bin/flatpak",
                "run",
                "--command=brave",
                "--file-forwarding",
                "com.brave.Browser",
                "--name=",
                "--icon",
            ]
        );
    }

    #[test]
    fn preserves_quoted_exec_arguments() {
        let desktop = Path::new("/tmp/test.desktop");
        let tokens = sanitize_exec_tokens(
            r#""/opt/Brave Browser/brave" --profile-directory="Default Profile""#,
            desktop,
        )
        .unwrap();
        assert_eq!(
            tokens,
            vec![
                "/opt/Brave Browser/brave",
                "--profile-directory=Default Profile"
            ]
        );
    }

    #[test]
    fn returns_unsupported_target_type_cleanly() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("hub-shortcuts.toml");
        fs::write(
            &config,
            r#"
[intents.browser]
target_type = "hub_launch"
desktop_path = ""
"#,
        )
        .unwrap();

        let err = launch_intent_at_path("browser", &config, |_program, _args| Ok(())).unwrap_err();
        assert!(matches!(
            err,
            IntentRuntimeError::InvalidDesktopFile { .. }
                | IntentRuntimeError::UnsupportedTargetType { .. }
                | IntentRuntimeError::NoPreferredAppConfigured { .. }
        ));
        let loaded = IntentPrefsService::load_saved_target_at_path(&config, "browser")
            .unwrap()
            .unwrap();
        assert!(matches!(
            loaded,
            SavedIntentTarget::Unsupported { target_type, .. } if target_type == "hub_launch"
        ));
    }

    #[test]
    fn reports_missing_preference_and_missing_desktop_file() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("hub-shortcuts.toml");
        fs::write(&config, "").unwrap();

        let none = IntentPrefsService::load_saved_target_at_path(&config, "browser").unwrap();
        assert!(none.is_none());

        fs::write(
            &config,
            r#"
[intents.browser]
target_type = "desktop"
desktop_path = "/tmp/does-not-exist.desktop"
"#,
        )
        .unwrap();
        let result = launch_intent_at_path("browser", &config, |_program, _args| Ok(()));
        assert!(matches!(
            result,
            Err(IntentRuntimeError::SavedAppMissing { .. })
        ));
    }

    #[test]
    fn launches_resolved_desktop_exec() {
        let dir = tempdir().unwrap();
        let config = dir.path().join("hub-shortcuts.toml");
        let desktop = dir.path().join("brave.desktop");
        write_desktop_file(&desktop, r#""/usr/bin/brave" --incognito %U"#);
        fs::write(
            &config,
            format!(
                r#"
[intents.browser]
target_type = "desktop"
desktop_path = "{}"
"#,
                desktop.display()
            ),
        )
        .unwrap();

        let mut captured: Option<(String, Vec<String>)> = None;
        let result = launch_intent_at_path("browser", &config, |program, args| {
            captured = Some((program.to_string(), args.to_vec()));
            Ok(())
        });
        assert!(result.is_ok());
        assert_eq!(
            captured,
            Some((
                "/usr/bin/brave".to_string(),
                vec!["--incognito".to_string()]
            ))
        );
    }
}
