use std::{
    env, fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::desktop;
use tempfile;

fn update_desktop_icon(desktop_path: &Path, icon_name: &str) -> io::Result<()> {
    let contents = fs::read_to_string(desktop_path)?;

    let mut had_icon = false;
    let mut out = String::new();

    for line in contents.lines() {
        if line.trim_start().starts_with("Icon=") {
            had_icon = true;
            out.push_str(&format!("Icon={}\n", icon_name));
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }

    if !had_icon {
        out.push_str(&format!("Icon={}\n", icon_name));
    }

    fs::write(desktop_path, out)?;
    Ok(())
}

/// Try to extract an icon from the given AppImage and install it into a freedesktop icon dir.
/// Returns the path to the installed icon on success, or None on failure.
fn install_appimage_icon(appimage_path: &Path, app_name: &str) -> Option<PathBuf> {
    let sanitized_app_name = {
        let mut s = String::new();
        for ch in app_name.chars() {
            if ch.is_ascii_alphanumeric() {
                s.push(ch.to_ascii_lowercase());
            } else if ch.is_whitespace() {
                s.push('_');
            }
        }
        s
    };
    let sanitized_search = sanitized_app_name.to_ascii_lowercase();
    let tmp_dir = tempfile::tempdir().ok()?;

    let status = Command::new(appimage_path)
        .arg("--appimage-extract")
        .current_dir(&tmp_dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?;
    if !status.success() {
        return None;
    }

    let squashfs_root = tmp_dir.path().join("squashfs-root");
    if !squashfs_root.is_dir() {
        return None;
    }

    let mut stack = vec![squashfs_root];
    let mut selected_icon: Option<PathBuf> = None;
    let mut fallback_png: Option<PathBuf> = None;

    'walk: while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir).ok()?;
        for entry in entries {
            let entry = entry.ok()?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }

            let ext = match path.extension().and_then(|e| e.to_str()) {
                Some(ext) => ext.to_ascii_lowercase(),
                None => continue,
            };
            if ext != "png" && ext != "svg" {
                continue;
            }

            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();

            if !sanitized_search.is_empty() && stem.contains(&sanitized_search) {
                selected_icon = Some(path);
                break 'walk;
            }

            if ext == "png" && fallback_png.is_none() {
                fallback_png = Some(path);
            }
        }
    }

    let icon_path = selected_icon.or(fallback_png)?;

    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let target_dir = PathBuf::from(home).join(".local/share/icons/hicolor/256x256/apps");
    fs::create_dir_all(&target_dir).ok()?;

    let file_name = if sanitized_app_name.is_empty() {
        "appimage".to_string()
    } else {
        sanitized_app_name
    };
    let target_path = target_dir.join(format!("{file_name}.png"));

    fs::copy(icon_path, &target_path).ok()?;

    Some(target_path)
}

/// Install an AppImage from a local file path.
///
/// Steps:
///   - Ensure AIOS appimages directory exists
///   - Copy the AppImage into it
///   - Mark it executable
///   - Create a launcher (.desktop) pointing to the installed path
///
/// Returns: (success, logs)
pub fn install_appimage_file(path: &Path, display_name: &str) -> io::Result<(bool, String)> {
    let mut log = String::new();

    let src = path;
    if !src.exists() {
        log.push_str(&format!(
            "✘ AppImage source file does not exist: {}\n",
            src.display()
        ));
        return Ok((false, log));
    }

    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let dest_dir = PathBuf::from(home).join(".local/share/aios/appimages");
    fs::create_dir_all(&dest_dir)?;

    let file_name = src
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("AppImage");

    let dest_path = dest_dir.join(file_name);

    // Copy the AppImage into AIOS-managed location
    log.push_str(&format!("$ cp {} {}\n", src.display(), dest_path.display()));
    fs::copy(src, &dest_path)?;

    // Ensure it's executable
    let mut perms = fs::metadata(&dest_path)?.permissions();
    let mode = perms.mode();
    if mode & 0o111 == 0 {
        perms.set_mode(mode | 0o111);
        fs::set_permissions(&dest_path, perms)?;
        log.push_str(&format!(
            "Marked AppImage as executable: {}\n",
            dest_path.display()
        ));
    }

    // Create desktop launcher
    let mut desktop_launcher: Option<PathBuf> = None;
    match desktop::create_appimage_launcher(&dest_path, display_name) {
        Ok(desktop_path) => {
            desktop_launcher = Some(desktop_path.clone());
            log.push_str(&format!(
                "✔ AIOS: Created AppImage launcher at: {}\n",
                desktop_path.display()
            ));
        }
        Err(e) => {
            log.push_str(&format!(
                "✘ AIOS: Failed to create AppImage launcher: {e}\n"
            ));
            log.push_str("You can still run it directly from the installed path.\n");
        }
    }

    log.push_str(&format!(
        "✔ AIOS: AppImage installed to: {}\n",
        dest_path.display()
    ));

    if let Some(desktop_path) = desktop_launcher.as_deref() {
        if let Some(icon_path) = install_appimage_icon(&dest_path, display_name) {
            if let Some(file_stem) = icon_path.file_stem().and_then(|s| s.to_str()) {
                let icon_name = file_stem.to_string();
                let _ = update_desktop_icon(desktop_path, &icon_name);
                log.push_str(&format!(
                    "AIOS: Installed AppImage icon at: {}\n",
                    icon_path.display()
                ));
                log.push_str(&format!("AIOS: Updated launcher icon to: {}\n", icon_name));
            }
        }
    }

    Ok((true, log))
}
