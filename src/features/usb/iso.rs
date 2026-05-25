use std::{env, path::PathBuf};

#[derive(Debug, Clone)]
pub struct IsoEntry {
    pub name: String,
    pub path: PathBuf,
}

impl IsoEntry {
    pub fn display_name(&self) -> String {
        self.name.clone()
    }
}

pub fn detect_isos() -> Vec<IsoEntry> {
    let mut result = Vec::new();
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(d) = dirs::download_dir() {
        candidates.push(d);
    }
    if let Ok(home) = env::var("HOME") {
        let home = PathBuf::from(home);
        candidates.push(home.clone());
        candidates.push(home.join("Downloads"));
        candidates.push(home.join("Download"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd);
    }

    candidates.sort();
    candidates.dedup();

    for dir in candidates {
        if !dir.is_dir() {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                    continue;
                };
                if ext.eq_ignore_ascii_case("iso") {
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    result.push(IsoEntry { name, path });
                }
            }
        }
    }

    result
}
