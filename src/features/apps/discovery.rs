//! Apps discovery/query helpers.
//!
//! These functions own the current system-app discovery logic without changing
//! the existing Installed List runtime flow in `src/ui.rs`.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use crate::features::apps::state::{DiscoveredApp, DiscoveredSource};

#[derive(Clone)]
struct DesktopEntryInfo {
    name: String,
    exec: Option<String>,
    hidden: bool,
    nodisplay: bool,
    entry_type: Option<String>,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct DiscoveryStats {
    pub scanned: usize,
    pub accepted: usize,
    pub skipped_existing: usize,
    pub skipped_hidden: usize,
    pub skipped_type: usize,
    pub skipped_parse: usize,
}

pub fn discover_system_apps(
    existing_launcher_paths: &BTreeSet<String>,
    existing_packages: &BTreeSet<String>,
) -> (Vec<DiscoveredApp>, DiscoveryStats) {
    let mut apps = Vec::new();
    let mut stats = DiscoveryStats::default();
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let roots = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from(format!("{home}/.local/share/applications")),
        PathBuf::from(format!(
            "{home}/.local/share/flatpak/exports/share/applications"
        )),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ];

    for root in &roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("desktop") {
                continue;
            }
            stats.scanned += 1;
            let path_str = path.to_string_lossy().to_string();
            if existing_launcher_paths.contains(&path_str) {
                stats.skipped_existing += 1;
                continue;
            }
            let Some(info) = parse_desktop_file(&path) else {
                stats.skipped_parse += 1;
                continue;
            };
            if info.hidden || info.nodisplay {
                stats.skipped_hidden += 1;
                continue;
            }
            if let Some(entry_type) = info.entry_type.as_deref() {
                if entry_type != "Application" {
                    stats.skipped_type += 1;
                    continue;
                }
            }
            let package_name = resolve_package_owner(&path);
            if let Some(pkg) = package_name.as_ref() {
                if existing_packages.contains(pkg) {
                    stats.skipped_existing += 1;
                    continue;
                }
            }
            let source = classify_source(&path, info.exec.as_deref(), package_name.is_some());
            apps.push(DiscoveredApp {
                name: info.name,
                exec: info.exec,
                desktop_path: path,
                package_name,
                source,
            });
            stats.accepted += 1;
        }
    }

    apps.sort_by_key(|a| a.name.to_lowercase());
    (apps, stats)
}

fn classify_source(path: &Path, exec: Option<&str>, has_package_owner: bool) -> DiscoveredSource {
    let path_text = path.to_string_lossy().to_lowercase();
    let exec_text = exec.unwrap_or("").to_lowercase();

    if path_text.contains("/flatpak/exports/share/applications")
        || exec_text.contains("/usr/bin/flatpak run")
        || exec_text.starts_with("flatpak run")
    {
        return DiscoveredSource::Flatpak;
    }

    if exec_text.contains(".appimage") || path_text.contains("/.local/share/aios/appimages/") {
        return DiscoveredSource::AppImage;
    }

    if has_package_owner {
        return DiscoveredSource::SystemPackage;
    }

    DiscoveredSource::LocalDesktop
}

fn parse_desktop_file(path: &Path) -> Option<DesktopEntryInfo> {
    let data = fs::read_to_string(path).ok()?;
    let mut name: Option<String> = None;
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
        if name.is_none() && line.starts_with("Name=") {
            name = Some(line.trim_start_matches("Name=").to_string());
        } else if exec.is_none() && line.starts_with("Exec=") {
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
    name.map(|n| DesktopEntryInfo {
        name: n,
        exec,
        hidden,
        nodisplay,
        entry_type,
    })
}

fn resolve_package_owner(path: &Path) -> Option<String> {
    let output = Command::new("dpkg")
        .args(["-S", path.to_string_lossy().as_ref()])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout.lines().next()?;
    let pkg = line.split(':').next()?.trim();
    if pkg.is_empty() {
        None
    } else {
        Some(pkg.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_flatpak_export_entries() {
        let source = classify_source(
            Path::new("/var/lib/flatpak/exports/share/applications/com.brave.Browser.desktop"),
            Some("/usr/bin/flatpak run --command=brave com.brave.Browser"),
            false,
        );
        assert_eq!(source, DiscoveredSource::Flatpak);
    }

    #[test]
    fn classifies_appimage_entries() {
        let source = classify_source(
            Path::new("/home/robert/.local/share/applications/Brave-Arch-x86-64.desktop"),
            Some("/home/robert/.local/share/aios/appimages/Brave-Arch-x86-64.appimage"),
            false,
        );
        assert_eq!(source, DiscoveredSource::AppImage);
    }
}
