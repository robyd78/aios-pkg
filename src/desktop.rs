use std::{
    env, fs, io,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::Command,
};

/// Try to detect the "primary" command for a package by looking at its installed
/// binaries under /usr/bin and /usr/games.
///
/// Example:
///   pkg: "moc"
///   dpkg-query -L moc → /usr/bin/mocp
///   -> returns Some("mocp")
fn detect_primary_command(pkg_name: &str) -> Option<String> {
    let output = Command::new("dpkg-query")
        .args(["-L", pkg_name])
        .output()
        .ok()?; // if this fails, just give up

    let stdout = String::from_utf8_lossy(&output.stdout);

    // Collect candidate binaries
    let mut candidates: Vec<String> = stdout
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.starts_with("/usr/bin/") || line.starts_with("/usr/games/") {
                Some(line.rsplit('/').next().unwrap_or("").to_string())
            } else {
                None
            }
        })
        .collect();

    candidates.sort();
    candidates.dedup();

    if candidates.is_empty() {
        return None;
    }

    // 1) If exactly one candidate, use it.
    if candidates.len() == 1 {
        return Some(candidates[0].clone());
    }

    // 2) Exact match with pkg name?
    if let Some(cmd) = candidates.iter().find(|c| c == &pkg_name) {
        return Some(cmd.clone());
    }

    // 3) Starts with pkg name? (e.g. mocp for moc)
    if let Some(cmd) = candidates.iter().find(|c| c.starts_with(pkg_name)) {
        return Some(cmd.clone());
    }

    // 4) Otherwise, give up and let caller fall back.
    None
}

/// Check if the package already ships any .desktop file.
/// If yes, we should NOT create our own launcher.
pub fn package_has_desktop_entry(pkg_name: &str) -> io::Result<bool> {
    let output = Command::new("dpkg-query").args(["-L", pkg_name]).output()?;

    let stdout = String::from_utf8_lossy(&output.stdout);

    Ok(stdout.lines().any(|line| line.trim().ends_with(".desktop")))
}

/// Return the first package-provided .desktop file path, if any.
pub fn package_desktop_entry_path(pkg_name: &str) -> Option<PathBuf> {
    let output = Command::new("dpkg-query")
        .args(["-L", pkg_name])
        .output()
        .ok()?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut entries: Vec<String> = stdout
        .lines()
        .map(|line| line.trim())
        .filter(|line| line.ends_with(".desktop"))
        .map(|line| line.to_string())
        .collect();

    entries.sort();
    entries.dedup();

    let mut best: Option<(i32, PathBuf)> = None;
    for entry in entries {
        let path = PathBuf::from(&entry);
        let Some(meta) = parse_desktop_entry(&path) else {
            continue;
        };
        if let Some(score) = score_desktop_entry(&path, &meta, pkg_name) {
            match &best {
                Some((best_score, best_path)) => {
                    if score > *best_score
                        || (score == *best_score
                            && path.to_string_lossy() < best_path.to_string_lossy())
                    {
                        best = Some((score, path));
                    }
                }
                None => best = Some((score, path)),
            }
        }
    }

    if let Some((_, path)) = best {
        return Some(path);
    }

    None
}

/// Return the first .desktop file path from any of the given packages.
pub fn first_desktop_entry_for_packages(packages: &[String]) -> Option<PathBuf> {
    for pkg in packages {
        if let Some(path) = package_desktop_entry_path(pkg) {
            return Some(path);
        }
    }
    None
}

#[derive(Debug)]
struct DesktopEntryMeta {
    exec: Option<String>,
    hidden: bool,
    nodisplay: bool,
    entry_type: Option<String>,
}

fn parse_desktop_entry(path: &Path) -> Option<DesktopEntryMeta> {
    let data = fs::read_to_string(path).ok()?;
    let mut exec: Option<String> = None;
    let mut hidden = false;
    let mut nodisplay = false;
    let mut entry_type: Option<String> = None;
    let mut in_desktop_entry = false;
    for line in data.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        if exec.is_none() && line.starts_with("Exec=") {
            exec = Some(line.trim_start_matches("Exec=").to_string());
        } else if line.starts_with("Hidden=") {
            hidden = line
                .trim_start_matches("Hidden=")
                .eq_ignore_ascii_case("true");
        } else if line.starts_with("NoDisplay=") {
            nodisplay = line
                .trim_start_matches("NoDisplay=")
                .eq_ignore_ascii_case("true");
        } else if entry_type.is_none() && line.starts_with("Type=") {
            entry_type = Some(line.trim_start_matches("Type=").to_string());
        }
    }
    Some(DesktopEntryMeta {
        exec,
        hidden,
        nodisplay,
        entry_type,
    })
}

fn score_desktop_entry(path: &Path, meta: &DesktopEntryMeta, pkg_name: &str) -> Option<i32> {
    if meta.hidden || meta.nodisplay {
        return None;
    }
    if meta
        .exec
        .as_ref()
        .map(|v| v.trim().is_empty())
        .unwrap_or(true)
    {
        return None;
    }
    if let Some(entry_type) = meta.entry_type.as_deref() {
        if entry_type != "Application" {
            return None;
        }
    }

    let filename = path.file_name()?.to_string_lossy().to_lowercase();
    let pkg_lc = pkg_name.to_lowercase();
    let mut score = 100;
    if filename == format!("{pkg_lc}.desktop") {
        score += 30;
    } else if filename.starts_with(&pkg_lc) {
        score += 15;
    }
    if is_helper_desktop_name(&filename) {
        score -= 50;
    }
    Some(score)
}

fn is_helper_desktop_name(name: &str) -> bool {
    let keywords = ["autostart", "daemon", "service", "url-handler"];
    keywords.iter().any(|k| name.contains(k))
}

/// Create a .desktop launcher for a terminal app installed via apt.
/// Returns the path to the created .desktop file.
///
/// For now we:
///   - Skip creation if the package already has a .desktop entry
///   - Try to detect the real binary name (mocp for moc, etc.)
///   - Use a generic terminal icon
///   - Launch via a configurable terminal (env TERMINAL), then fall back.
pub fn create_terminal_launcher(pkg_name: &str, display_name: &str) -> io::Result<PathBuf> {
    // If package already provides a desktop entry, skip creating our own.
    if let Ok(true) = package_has_desktop_entry(pkg_name) {
        return Err(io::Error::new(
            ErrorKind::AlreadyExists,
            "Package already provides a .desktop entry; skipping AIOS launcher",
        ));
    }

    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let applications_dir = PathBuf::from(home).join(".local/share/applications");
    fs::create_dir_all(&applications_dir)?;

    let filename = format!("{}.desktop", pkg_name);
    let desktop_path = applications_dir.join(filename);

    // Try to find the real binary name; fall back to package name.
    let command = detect_primary_command(pkg_name).unwrap_or_else(|| pkg_name.to_string());

    let terminal = pick_terminal();
    let exec = format!("{terminal} -e {}", command);

    let content = format!(
        "[Desktop Entry]
Type=Application
Name={name}
Comment=Installed via AIOS Installer
Exec={exec}
Icon=utilities-terminal
Categories=Utility;
Terminal=false
",
        name = display_name,
        exec = exec,
    );

    fs::write(&desktop_path, content)?;

    Ok(desktop_path)
}

fn pick_terminal() -> String {
    // Prefer user override.
    if let Ok(t) = env::var("TERMINAL") {
        let t = t.trim();
        if !t.is_empty() {
            return t.to_string();
        }
    }

    // Prefer ghostty in your target environment, then common fallbacks.
    let candidates = [
        "ghostty",
        "x-terminal-emulator",
        "gnome-terminal",
        "konsole",
        "kitty",
        "wezterm",
        "alacritty",
        "foot",
        "lxterminal",
        "xfce4-terminal",
        "mate-terminal",
    ];

    for c in candidates {
        if which_in_path(c) {
            return c.to_string();
        }
    }

    // Last resort: hope it's available at runtime.
    "x-terminal-emulator".to_string()
}

fn which_in_path(bin: &str) -> bool {
    if bin.is_empty() {
        return false;
    }
    if bin.contains('/') {
        return Path::new(bin).exists();
    }
    let Ok(path_var) = env::var("PATH") else {
        return false;
    };
    for dir in path_var.split(':') {
        if dir.is_empty() {
            continue;
        }
        let p = Path::new(dir).join(bin);
        if p.exists() {
            return true;
        }
    }
    false
}

/// Create a .desktop launcher for an AppImage.
///
/// - Does NOT depend on dpkg or packages
/// - Uses the full AppImage path in Exec=
/// - Lets the AppImage handle its own windowing and icon if it embeds one.
pub fn create_appimage_launcher(appimage_path: &Path, display_name: &str) -> io::Result<PathBuf> {
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let applications_dir = PathBuf::from(home).join(".local/share/applications");
    fs::create_dir_all(&applications_dir)?;

    // Use the filename (without extension) as the desktop filename/id
    let stem = appimage_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("AppImage");

    let desktop_path = applications_dir.join(format!("{}.desktop", stem));

    let exec = appimage_path.to_str().unwrap_or("/usr/bin/env");

    let content = format!(
        "[Desktop Entry]
Type=Application
Name={name}
Comment=AppImage installed via AIOS Installer
Exec=\"{exec}\"
Icon=applications-other
Categories=Utility;
Terminal=false
",
        name = display_name,
        exec = exec,
    );

    fs::write(&desktop_path, content)?;

    Ok(desktop_path)
}

/// Create a .desktop launcher for a tarball-installed app.
pub fn create_tarball_launcher(
    app_id: &str,
    display_name: &str,
    exec_path: &Path,
    icon_name: Option<&str>,
) -> io::Result<PathBuf> {
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let applications_dir = PathBuf::from(home).join(".local/share/applications");
    fs::create_dir_all(&applications_dir)?;

    let desktop_path = applications_dir.join(format!("{}.desktop", app_id));
    let exec = exec_path.to_string_lossy();
    let icon = icon_name.unwrap_or("applications-other");

    let content = format!(
        "[Desktop Entry]
Type=Application
Name={name}
Comment=Tarball app installed via AIOS Installer
Exec=\"{exec}\"
Icon={icon}
Categories=Utility;
Terminal=false
",
        name = display_name,
        exec = exec,
        icon = icon,
    );

    fs::write(&desktop_path, content)?;

    Ok(desktop_path)
}
