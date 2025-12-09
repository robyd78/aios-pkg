use std::{
    env, fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

use crate::desktop;

/// Result: (success, log)
pub fn install_tarball(file: &Path, app_id: &str) -> io::Result<(bool, String)> {
    let mut log = String::new();

    let home = env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let home_path = PathBuf::from(&home);
    let install_root = home_path.join(".local/share/aios/tarapps");
    let target_dir = install_root.join(app_id);
    fs::create_dir_all(&target_dir)?;

    log.push_str(&format!(
        "$ tar -xf {} -C {}\n",
        file.display(),
        target_dir.display()
    ));

    let output = Command::new("tar")
        .arg("-xf")
        .arg(file)
        .arg("-C")
        .arg(&target_dir)
        .output();

    let output = match output {
        Ok(o) => o,
        Err(e) => {
            log.push_str(&format!("✘ Failed to spawn tar: {e}\n"));
            return Ok((false, log));
        }
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    if !stdout.trim().is_empty() {
        log.push_str(stdout.as_ref());
        if !stdout.ends_with('\n') {
            log.push('\n');
        }
    }
    if !stderr.trim().is_empty() {
        log.push_str(stderr.as_ref());
        if !stderr.ends_with('\n') {
            log.push('\n');
        }
    }

    if !output.status.success() {
        let code = output.status.code().unwrap_or(-1);
        log.push_str(&format!(
            "✘ Tar extraction failed with exit code {code}\n"
        ));
        return Ok((false, log));
    }

    let main_exe = match find_main_executable(&target_dir) {
        Some(p) => p,
        None => {
            log.push_str("✘ Could not detect main executable in extracted tarball.\n");
            return Ok((false, log));
        }
    };

    ensure_executable(&main_exe);

    let sanitized_app_id = sanitize_app_id(app_id);
    let mut icon_name: Option<String> = None;

    if let Some(icon_source) = find_icon(&target_dir, app_id) {
        let icon_target_dir = home_path.join(".local/share/icons/hicolor/256x256/apps");
        if fs::create_dir_all(&icon_target_dir).is_ok() {
            let target_icon_path = icon_target_dir.join(format!("{sanitized_app_id}.png"));
            if fs::copy(&icon_source, &target_icon_path).is_ok() {
                log.push_str(&format!(
                    "AIOS: Installed tarball icon at: {}\n",
                    target_icon_path.display()
                ));
                icon_name = Some(sanitized_app_id.clone());
            }
        }
    }

    match desktop::create_tarball_launcher(
        app_id,
        app_id,
        &main_exe,
        icon_name.as_deref(),
    ) {
        Ok(desktop_path) => {
            log.push_str(&format!(
                "AIOS: Created desktop launcher at: {}\n",
                desktop_path.display()
            ));
        }
        Err(e) => {
            log.push_str(&format!(
                "⚠ AIOS: Failed to create desktop launcher: {e}\n"
            ));
        }
    }

    log.push_str(&format!(
        "✔ AIOS: Tarball installed to: {}\n",
        target_dir.display()
    ));

    Ok((true, log))
}

fn sanitize_app_id(app_id: &str) -> String {
    let mut s = String::new();
    for ch in app_id.chars() {
        if ch.is_ascii_alphanumeric() {
            s.push(ch.to_ascii_lowercase());
        } else {
            s.push('_');
        }
    }
    if s.is_empty() {
        "tarapp".to_string()
    } else {
        s
    }
}

fn ensure_executable(path: &Path) {
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.mode() & 0o111 == 0 {
            perms.set_mode(perms.mode() | 0o111);
            let _ = fs::set_permissions(path, perms);
        }
    }
}

fn is_executable(path: &Path) -> bool {
    fs::metadata(path)
        .map(|m| m.permissions().mode() & 0o111 != 0 && m.is_file())
        .unwrap_or(false)
}

fn first_executable_in_dir(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries {
        let entry = entry.ok()?;
        let path = entry.path();
        if path.is_file() && is_executable(&path) {
            return Some(path);
        }
    }
    None
}

fn find_main_executable(dir: &Path) -> Option<PathBuf> {
    if let Some(exec) = first_executable_in_dir(dir) {
        return Some(exec);
    }

    let mut subdirs = Vec::new();
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries {
        if let Ok(entry) = entry {
            let path = entry.path();
            if path.is_dir() {
                subdirs.push(path);
            }
        }
    }

    for sub in subdirs {
        if let Some(exec) = first_executable_in_dir(&sub) {
            return Some(exec);
        }
    }

    None
}

fn find_icon(base: &Path, app_id: &str) -> Option<PathBuf> {
    let search = app_id.to_ascii_lowercase();
    let locations = [
        base.join("share/icons"),
        base.join("share/pixmaps"),
        base.to_path_buf(),
    ];

    for loc in locations {
        if let Some(icon) = find_icon_in_tree(&loc, &search) {
            return Some(icon);
        }
    }

    None
}

fn find_icon_in_tree(root: &Path, search: &str) -> Option<PathBuf> {
    if !root.exists() {
        return None;
    }

    let mut stack = vec![root.to_path_buf()];
    let mut fallback: Option<PathBuf> = None;

    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };

        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }

            let ext = match path.extension().and_then(|e| e.to_str()) {
                Some(e) => e.to_ascii_lowercase(),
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

            if stem.contains(search) {
                return Some(path);
            }

            if fallback.is_none() {
                fallback = Some(path);
            }
        }
    }

    fallback
}
