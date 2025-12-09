use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Try to locate the icon for the given Flatpak application ID or ref
/// and install a copy into ~/.local/share/icons/hicolor/256x256/apps.
/// Returns the installed icon path on success, or None on failure.
fn install_flatpak_icon(app_id_or_ref: &str) -> Option<PathBuf> {
    let output = Command::new("flatpak")
        .args(["info", "--show-icon", app_id_or_ref])
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }

    let icon_path_str = String::from_utf8(output.stdout).ok()?;
    let icon_path_str = icon_path_str.trim();
    if icon_path_str.is_empty() {
        return None;
    }

    let icon_source = Path::new(icon_path_str);
    if !icon_source.exists() {
        return None;
    }

    let sanitized = {
        let mut s = String::new();
        for ch in app_id_or_ref.chars() {
            if ch.is_ascii_alphanumeric() {
                s.push(ch.to_ascii_lowercase());
            } else {
                s.push('_');
            }
        }
        if s.is_empty() {
            "flatpak".to_string()
        } else {
            s
        }
    };

    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let target_dir = PathBuf::from(home).join(".local/share/icons/hicolor/256x256/apps");
    fs::create_dir_all(&target_dir).ok()?;

    let target_path = target_dir.join(format!("{sanitized}.png"));
    fs::copy(icon_source, &target_path).ok()?;

    Some(target_path)
}

/// Install a Flatpak bundle or .flatpakref from a local file.
///
/// We call `flatpak install --user --assumeyes <file>`
/// For .flatpakref we add `--from`.
///
/// Returns: (success, logs)
pub fn install_flatpak_file(path: &Path) -> io::Result<(bool, String)> {
    let mut log = String::new();

    let file_str = path.to_string_lossy().to_string();
    log.push_str(&format!(
        "$ flatpak install --user --assumeyes {}\n",
        file_str
    ));

    // Decide args based on extension
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let mut args = vec!["install", "--user", "--assumeyes"];

    let mut app_id_or_ref: Option<String> = None;
    if ext == "flatpakref" {
        // .flatpakref references a remote; use --from
        args.push("--from");
        if let Ok(contents) = fs::read_to_string(path) {
            let mut ref_line: Option<String> = None;
            let mut name_line: Option<String> = None;
            for line in contents.lines() {
                if let Some(val) = line.strip_prefix("Ref=") {
                    ref_line = Some(val.trim().to_string());
                } else if let Some(val) = line.strip_prefix("Name=") {
                    name_line = Some(val.trim().to_string());
                }
            }
            app_id_or_ref = ref_line.or(name_line);
        }
    }

    if app_id_or_ref.is_none() {
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
            if !stem.is_empty() {
                app_id_or_ref = Some(stem.to_string());
            }
        }
    }

    args.push(&file_str);

    let output = Command::new("flatpak")
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output();

    let output = match output {
        Ok(o) => o,
        Err(e) => {
            log.push_str(&format!(
                "✘ Failed to spawn flatpak: {e}\n\
                 Is flatpak installed on this system?\n"
            ));
            return Ok((false, log));
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    if !stdout.trim().is_empty() {
        log.push_str(&stdout);
        if !stdout.ends_with('\n') {
            log.push('\n');
        }
    }
    if !stderr.trim().is_empty() {
        log.push_str(&stderr);
        if !stderr.ends_with('\n') {
            log.push('\n');
        }
    }

    let code = output.status.code().unwrap_or(-1);
    log.push_str(&format!("[exit code: {code}]\n"));

    if code == 0 {
        if let Some(app_id) = app_id_or_ref.as_deref() {
            if let Some(icon_path) = install_flatpak_icon(app_id) {
                log.push_str(&format!(
                    "AIOS: Installed Flatpak icon at: {}\n",
                    icon_path.display()
                ));
            }
        }
    }

    Ok((code == 0, log))
}
