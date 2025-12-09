use std::{io, path::Path, process::Command};

#[derive(Default, Debug, Clone)]
pub struct DebMetadata {
    pub package: String,
    pub version: String,
    pub architecture: String,
    pub depends: String,
}

pub fn read_deb_metadata(path: &Path) -> io::Result<DebMetadata> {
    let output = Command::new("dpkg-deb")
        .args(["-f", path.to_str().unwrap_or_default()])
        .output()?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut meta = DebMetadata::default();

    for line in stdout.lines() {
        if let Some(rest) = line.strip_prefix("Package:") {
            meta.package = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("Version:") {
            meta.version = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("Architecture:") {
            meta.architecture = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("Depends:") {
            meta.depends = rest.trim().to_string();
        }
    }

    Ok(meta)
}

/// Run `apt-get -s install TARGET` to simulate the install.
///
/// `target` can be:
///   - "./file.deb"
///   - "package-name"
///
/// Returns: (safe_to_install, list_of_packages, list_of_missing_deps)
pub fn simulate_install(target: &str) -> io::Result<(bool, Vec<String>, Vec<String>)> {
    let output = Command::new("apt-get")
        .args(["-s", "install", target])
        .output()?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    let _raw = format!("{}\n{}", stdout, stderr);

    let mut install_list = Vec::new();
    let mut missing = Vec::new();
    let mut safe = true;

    for line in stdout.lines() {
        // Lines like: Inst localsend [1.17.0] ...
        if line.trim_start().starts_with("Inst ") {
            if let Some(pkg) = line.split_whitespace().nth(1) {
                install_list.push(pkg.to_string());
            }
        }

        // Very rough detection of broken deps
        if line.contains("unmet dependencies") || line.contains("BROKEN") {
            safe = false;
        }

        if line.contains("Depends:") && line.contains("but it is not going to be installed") {
            safe = false;
            if let Some(dep_part) = line.split("Depends:").nth(1) {
                let dep = dep_part.split(',').next().unwrap_or("").trim().to_string();
                if !dep.is_empty() {
                    missing.push(dep);
                }
            }
        }

        if line.starts_with("E:") {
            safe = false;
        }
    }

    Ok((safe, install_list, missing))
}
