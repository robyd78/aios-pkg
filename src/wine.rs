use std::{
    env,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone)]
pub struct WineConfig {
    pub wine_binary: String,
    pub wine_prefix: Option<PathBuf>,
    pub app_name: Option<String>,
}

impl Default for WineConfig {
    fn default() -> Self {
        Self {
            wine_binary: "wine".to_string(),
            wine_prefix: None,
            app_name: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct WineAppInfo {
    pub exe_path: PathBuf,
    pub size_bytes: u64,
    pub file_signature: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WineInstallStatus {
    Succeeded,
    Failed,
    Aborted,
}

#[derive(Debug, Clone)]
pub struct WineInstallResult {
    pub status: WineInstallStatus,
    pub exit_code: Option<i32>,
    pub log_path: Option<PathBuf>,
    pub output: String,
    pub wine_version: Option<String>,
    pub prefix_used: PathBuf,
}

fn io_err(e: io::Error, ctx: &str) -> String {
    format!("{ctx}: {e}")
}

pub fn detect_wine(cfg: &WineConfig) -> Result<String, String> {
    let out = Command::new(&cfg.wine_binary)
        .arg("--version")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                format!(
                    "Wine binary '{}' not found.\n\
AIOS expects Wine to be installed from your distribution.\n\
On Ubuntu / AIOS builds, install it with:\n\
  sudo apt update\n\
  sudo apt install --install-recommends wine\n\
Then run this installer again.",
                    cfg.wine_binary
                )
            } else {
                io_err(e, "Failed to execute wine --version")
            }
        })?;

    if !out.status.success() {
        return Err(format!(
            "Wine binary '{}' exists but returned non-zero status: {}",
            cfg.wine_binary,
            out.status
        ));
    }

    let version = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Ok(version)
}

pub fn collect_metadata(exe_path: &Path) -> Result<WineAppInfo, String> {
    if !exe_path.exists() {
        return Err(format!("EXE not found: {}", exe_path.display()));
    }

    let meta = fs::metadata(exe_path).map_err(|e| io_err(e, "Failed to stat EXE"))?;
    let size_bytes = meta.len();

    let file_signature = Command::new("file")
        .args(["-b", exe_path.to_string_lossy().as_ref()])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()
        .and_then(|o| {
            if o.status.success() {
                Some(String::from_utf8_lossy(&o.stdout).trim().to_string())
            } else {
                None
            }
        });

    Ok(WineAppInfo {
        exe_path: exe_path.to_path_buf(),
        size_bytes,
        file_signature,
    })
}

fn default_prefix(app_name: &str) -> Result<PathBuf, String> {
    let home = env::var("HOME").map_err(|e| format!("HOME not set: {e}"))?;
    let mut p = PathBuf::from(home);
    p.push(".local/share/aios-pkg/wine");
    fs::create_dir_all(&p).map_err(|e| io_err(e, "Failed to create base wine dir"))?;

    let slug = app_name
        .chars()
        .flat_map(|c| {
            if c.is_ascii_alphanumeric() {
                Some(c.to_ascii_lowercase())
            } else if c.is_whitespace() || c == '-' || c == '_' {
                Some('_')
            } else {
                None
            }
        })
        .collect::<String>();

    let slug = if slug.is_empty() { "app".to_string() } else { slug };

    p.push(slug);
    Ok(p)
}

pub fn ensure_prefix(cfg: &WineConfig) -> Result<PathBuf, String> {
    let app_name = cfg
        .app_name
        .clone()
        .unwrap_or_else(|| "aios-wine-app".to_string());

    let prefix = match &cfg.wine_prefix {
        Some(p) => p.clone(),
        None => default_prefix(&app_name)?,
    };

    let is_new = !prefix.exists();
    if is_new {
        fs::create_dir_all(&prefix)
            .map_err(|e| io_err(e, "Failed to create WINEPREFIX directory"))?;
    }

    if is_new {
        let mut cmd = Command::new(&cfg.wine_binary);
        cmd.arg("wineboot");
        cmd.env("WINEPREFIX", &prefix);
        cmd.stdout(Stdio::null());
        cmd.stderr(Stdio::null());

        let status = cmd
            .status()
            .map_err(|e| io_err(e, "Failed to run wineboot"))?;

        if !status.success() {
            return Err(format!(
                "wineboot failed for prefix {} (status={})",
                prefix.display(),
                status
            ));
        }
    }

    Ok(prefix)
}

fn write_log(app_name: &str, content: &str) -> Result<PathBuf, String> {
    let home = env::var("HOME").map_err(|e| format!("HOME not set: {e}"))?;
    let mut dir = PathBuf::from(home);
    dir.push(".local/share/aios-pkg/logs");
    fs::create_dir_all(&dir).map_err(|e| io_err(e, "Failed to create log dir"))?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let slug = app_name
        .chars()
        .flat_map(|c| {
            if c.is_ascii_alphanumeric() {
                Some(c.to_ascii_lowercase())
            } else if c.is_whitespace() || c == '-' || c == '_' {
                Some('_')
            } else {
                None
            }
        })
        .collect::<String>();

    let file_name = if slug.is_empty() {
        format!("wine-{now}.log")
    } else {
        format!("wine-{slug}-{now}.log")
    };

    dir.push(file_name);
    let mut f = fs::File::create(&dir).map_err(|e| io_err(e, "Failed to create log file"))?;
    f.write_all(content.as_bytes())
        .map_err(|e| io_err(e, "Failed to write log file"))?;
    Ok(dir)
}

pub fn install_with_wine(
    exe_path: &Path,
    cfg: &WineConfig,
) -> Result<WineInstallResult, String> {
    if !exe_path.exists() {
        return Err(format!("EXE not found: {}", exe_path.display()));
    }
    if exe_path.is_dir() {
        return Err(format!("Path is a directory, not an EXE: {}", exe_path.display()));
    }

    let wine_version = match detect_wine(cfg) {
        Ok(v) => Some(v),
        Err(e) => return Err(e),
    };

    let prefix = ensure_prefix(cfg)?;

    let parent_dir = exe_path
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));

    let mut cmd = Command::new(&cfg.wine_binary);
    cmd.arg(exe_path);
    cmd.current_dir(&parent_dir);
    cmd.env("WINEPREFIX", &prefix);
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    let output = cmd
        .output()
        .map_err(|e| io_err(e, "Failed to spawn wine process"))?;

    let mut combined = String::new();
    combined.push_str("=== STDOUT ===\n");
    combined.push_str(&String::from_utf8_lossy(&output.stdout));
    combined.push_str("\n=== STDERR ===\n");
    combined.push_str(&String::from_utf8_lossy(&output.stderr));

    let app_name = cfg
        .app_name
        .clone()
        .unwrap_or_else(|| exe_path.file_stem().unwrap_or_default().to_string_lossy().into());

    let log_path = write_log(&app_name, &combined).ok();
    let exit_code = output.status.code();

    let status = if output.status.success() {
        WineInstallStatus::Succeeded
    } else {
        WineInstallStatus::Failed
    };

    Ok(WineInstallResult {
        status,
        exit_code,
        log_path,
        output: combined,
        wine_version,
        prefix_used: prefix,
    })
}
