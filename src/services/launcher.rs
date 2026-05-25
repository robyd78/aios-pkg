//! Shared launcher helpers.
//!
//! These functions own small reusable launcher-path and legacy-launcher
//! operations without changing the current launcher flow orchestration.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

pub fn is_aios_launcher_path(path: &Path) -> bool {
    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let aios_dir = PathBuf::from(home).join(".local/share/applications");
    path.starts_with(&aios_dir)
}

pub fn migrate_legacy_launcher(path: &Path) -> io::Result<PathBuf> {
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid file name"))?;
    if !file_name.ends_with(".desktop.disabled") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a legacy launcher",
        ));
    }
    let base = file_name.trim_end_matches(".desktop.disabled");
    let new_name = format!("{base}.desktop");
    let new_path = path.with_file_name(new_name);
    fs::rename(path, &new_path)?;
    set_desktop_entry_nodisplay(&new_path, true)?;
    Ok(new_path)
}

pub fn desktop_entry_nodisplay(path: &Path) -> io::Result<Option<bool>> {
    let data = fs::read_to_string(path)?;
    let mut in_entry = false;
    let mut saw_entry = false;
    for line in data.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_entry = trimmed == "[Desktop Entry]";
            if in_entry {
                saw_entry = true;
            }
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(val) = trimmed.strip_prefix("NoDisplay=") {
            return Ok(Some(val.eq_ignore_ascii_case("true")));
        }
    }
    if saw_entry {
        Ok(None)
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "missing [Desktop Entry] section",
        ))
    }
}

pub fn set_desktop_entry_nodisplay(path: &Path, disable: bool) -> io::Result<()> {
    let data = fs::read_to_string(path)?;
    let mut out: Vec<String> = Vec::new();
    let mut in_entry = false;
    let mut saw_entry = false;
    let mut handled = false;
    let mut entry_idx: Option<usize> = None;

    for line in data.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_entry = trimmed == "[Desktop Entry]";
            if in_entry {
                saw_entry = true;
                entry_idx = Some(out.len());
            }
            out.push(line.to_string());
            continue;
        }
        if in_entry && trimmed.starts_with("NoDisplay=") {
            handled = true;
            if disable {
                out.push("NoDisplay=true".to_string());
            }
            continue;
        }
        out.push(line.to_string());
    }

    if !saw_entry {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "missing [Desktop Entry] section",
        ));
    }

    if disable && !handled {
        if let Some(idx) = entry_idx {
            out.insert(idx + 1, "NoDisplay=true".to_string());
        }
    }

    let current = desktop_entry_nodisplay(path).ok().flatten();
    if current == Some(disable) {
        return Ok(());
    }

    let mut output = out.join("\n");
    output.push('\n');
    fs::write(path, output)
}
