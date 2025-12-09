use std::{io, path::PathBuf};

use crate::{
    appimage,
    deb::{read_deb_metadata, simulate_install, DebMetadata},
    desktop, flatpak, tarball,
    install::install_pipeline_with_password,
    ui::spinner::Spinner,
    wine::{self, WineConfig, WineInstallStatus},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiMode {
    PackagePrompt, // waiting for a package name (apt mode)
    Info,
    SudoPrompt,
    Installing,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Deb,
    AptName,
    AppImage,
    FlatpakFile,
    Tarball,
    WineExe,
}

#[derive(Debug, Clone)]
pub struct App {
    pub backend: Backend,

    // Source mode
    pub file: Option<PathBuf>, // Some(path) => file mode, None => apt-by-name mode
    pub install_target: String, // What we pass to apt-get install (for deb/apt name)

    // For apt-name mode
    pub package_name_input: String, // text user types
    pub apt_package_name: Option<String>,

    // Metadata / state
    pub meta: DebMetadata,
    pub logs: String,
    pub status: String,
    pub mode: UiMode,
    pub install_spinner: Spinner,
    // sudo prompt state (for deb/apt)
    pub sudo_buffer: String,
    pub sudo_error: Option<String>,
    pub last_success: Option<bool>,
    // preflight / deps info
    pub will_install: Vec<String>,
    pub missing_deps: Vec<String>,
    pub safe_to_install: bool,
}

impl App {
    /// Create a new App.
    ///
    /// - If `file` is Some(path): file mode (.deb, .AppImage, .flatpak, .exe).
    /// - If `file` is None: apt-by-name mode.
    pub fn new(file: Option<PathBuf>) -> Self {
        match file {
            Some(path) => {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                let file_name_lower = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();

                if ext == "appimage" {
                    let file_name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("AppImage")
                        .to_string();

                    let status =
                        "AppImage ready. Press Enter or 'i' to install, 'q' to quit.".to_string();

                    return Self {
                        backend: Backend::AppImage,
                        file: Some(path),
                        install_target: String::new(),
                        package_name_input: String::new(),
                        apt_package_name: None,
                        meta: DebMetadata {
                            package: file_name,
                            version: String::new(),
                            architecture: String::new(),
                            depends: String::new(),
                        },
                        logs: String::new(),
                        status,
                        mode: UiMode::Info,
                        install_spinner: Spinner::default(),
                        sudo_buffer: String::new(),
                        sudo_error: None,
                        last_success: None,
                        will_install: Vec::new(),
                        missing_deps: Vec::new(),
                        safe_to_install: true,
                    };
                } else if file_name_lower.ends_with(".tar.gz")
                    || file_name_lower.ends_with(".tgz")
                    || file_name_lower.ends_with(".tar.xz")
                    || file_name_lower.ends_with(".tar.bz2")
                    || ext == "tar"
                {
                    let app_id = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("tarapp")
                        .to_string();

                    let status = "Tarball detected. Press Enter or 'i' to install into your home directory, 'q' to quit.".to_string();

                    return Self {
                        backend: Backend::Tarball,
                        file: Some(path),
                        install_target: String::new(),
                        package_name_input: String::new(),
                        apt_package_name: None,
                        meta: DebMetadata {
                            package: app_id,
                            version: String::new(),
                            architecture: String::new(),
                            depends: String::new(),
                        },
                        logs: String::new(),
                        status,
                        mode: UiMode::Info,
                        install_spinner: Spinner::default(),
                        sudo_buffer: String::new(),
                        sudo_error: None,
                        last_success: None,
                        will_install: Vec::new(),
                        missing_deps: Vec::new(),
                        safe_to_install: true,
                    };
                } else if ext == "flatpak" || ext == "flatpakref" {
                    let file_name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Flatpak")
                        .to_string();

                    let status = "Flatpak file ready. Press Enter or 'i' to install, 'q' to quit.".to_string();

                    return Self {
                        backend: Backend::FlatpakFile,
                        file: Some(path),
                        install_target: String::new(),
                        package_name_input: String::new(),
                        apt_package_name: None,
                        meta: DebMetadata {
                            package: file_name,
                            version: String::new(),
                            architecture: String::new(),
                            depends: String::new(),
                        },
                        logs: String::new(),
                        status,
                        mode: UiMode::Info,
                        install_spinner: Spinner::default(),
                        sudo_buffer: String::new(),
                        sudo_error: None,
                        last_success: None,
                        will_install: Vec::new(),
                        missing_deps: Vec::new(),
                        safe_to_install: true,
                    };
                } else if ext == "exe" {
                    let file_name = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("WindowsApp")
                        .to_string();

                    let mut logs = String::new();
                    if let Ok(info) = wine::collect_metadata(&path) {
                        use std::fmt::Write as _;
                        let _ = writeln!(logs, "Target: {}", info.exe_path.display());
                        let _ = writeln!(logs, "Size:   {} bytes", info.size_bytes);
                        if let Some(sig) = info.file_signature {
                            let _ = writeln!(logs, "File:   {sig}");
                        }
                        logs.push('\n');
                    }

                    logs.push_str("⚠ AIOS: Windows apps may not work correctly under Wine.\n");
                    logs.push_str(
                        "   Please check compatibility on https://appdb.winehq.org/ before installing.\n\n",
                    );

                    let status = "Windows EXE detected. Press Enter or 'i' to run installer via Wine, 'q' to quit.".to_string();

                    return Self {
                        backend: Backend::WineExe,
                        file: Some(path),
                        install_target: String::new(),
                        package_name_input: String::new(),
                        apt_package_name: None,
                        meta: DebMetadata {
                            package: file_name,
                            version: String::new(),
                            architecture: String::new(),
                            depends: String::new(),
                        },
                        logs,
                        status,
                        mode: UiMode::Info,
                        install_spinner: Spinner::default(),
                        sudo_buffer: String::new(),
                        sudo_error: None,
                        last_success: None,
                        will_install: Vec::new(),
                        missing_deps: Vec::new(),
                        safe_to_install: true,
                    };
                } else {
                    let meta = read_deb_metadata(&path).unwrap_or_default();
                    let target = path.to_string_lossy().to_string();

                    let (safe, will_install, missing) =
                        simulate_install(&target).unwrap_or((false, vec![], vec![]));

                    let status = if safe {
                        "Ready. Press Enter or 'i' to install, 'q' to quit.".to_string()
                    } else {
                        "Cannot install safely: dependencies unresolved.".to_string()
                    };

                    return Self {
                        backend: Backend::Deb,
                        file: Some(path),
                        install_target: target,
                        package_name_input: String::new(),
                        apt_package_name: None,
                        meta,
                        logs: String::new(),
                        status,
                        mode: UiMode::Info,
                        install_spinner: Spinner::default(),
                        sudo_buffer: String::new(),
                        sudo_error: None,
                        last_success: None,
                        will_install,
                        missing_deps: missing,
                        safe_to_install: safe,
                    };
                }
            }
            None => Self {
                backend: Backend::AptName,
                file: None,
                install_target: String::new(),
                package_name_input: String::new(),
                apt_package_name: None,
                meta: DebMetadata::default(),
                logs: String::new(),
                status:
                    "Enter a package name and press Enter to simulate install, or 'q' to quit."
                        .to_string(),
                mode: UiMode::PackagePrompt,
                install_spinner: Spinner::default(),
                sudo_buffer: String::new(),
                sudo_error: None,
                last_success: None,
                will_install: Vec::new(),
                missing_deps: Vec::new(),
                safe_to_install: false,
            },
        }
    }

    /// Called in apt-by-name mode after user presses Enter in the package prompt.
    pub fn prepare_from_package_name(&mut self) {
        let pkg = self.package_name_input.trim();
        if pkg.is_empty() {
            self.status = "Package name cannot be empty.".to_string();
            return;
        }

        self.backend = Backend::AptName;
        self.install_target = pkg.to_string();
        self.apt_package_name = Some(pkg.to_string());
        self.meta = DebMetadata::default();
        self.meta.package = pkg.to_string();

        let (safe, will_install, missing) =
            simulate_install(&self.install_target).unwrap_or((false, vec![], vec![]));

        self.safe_to_install = safe;
        self.will_install = will_install;
        self.missing_deps = missing;

        self.status = if safe {
            format!(
                "Simulation OK for '{}'. Press Enter or 'i' to install, 'q' to quit.",
                pkg
            )
        } else {
            format!("Cannot install '{}' safely: dependencies unresolved.", pkg)
        };

        self.mode = UiMode::Info;
    }

    pub fn begin_sudo_prompt(&mut self) {
        if !self.safe_to_install {
            self.status = "Cannot install: dependencies unresolved.".to_string();
            return;
        }

        match self.backend {
            Backend::AppImage => {
                // AppImage does not require sudo; install directly.
                self.install_appimage();
            }
            Backend::FlatpakFile => {
                // Flatpak-from-file is installed as user; no sudo.
                self.install_flatpak();
            }
            Backend::Tarball => {
                // Tarball installs are per-user; no sudo.
                self.install_tarball();
            }
            Backend::WineExe => {
                // Wine EXE: run via Wine, no sudo.
                self.install_wine_exe();
            }
            Backend::Deb | Backend::AptName => {
                self.mode = UiMode::SudoPrompt;
                self.sudo_buffer.clear();
                self.sudo_error = None;
                self.status = "AIOS needs your password to install this package.".to_string();
        }
    }

}

    fn install_flatpak(&mut self) {
        self.mode = UiMode::Installing;
        self.status = "Installing Flatpak… please wait.".to_string();
        self.logs.clear();
        self.install_spinner = Spinner::default();

        let path = match &self.file {
            Some(p) => p.clone(),
            None => {
                self.logs
                    .push_str("✘ Internal error: Flatpak install requested but no file set.\n");
                self.last_success = Some(false);
                self.status = "Installer internal error. Press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
                return;
            }
        };

        let display_name = if !self.meta.package.is_empty() {
            self.meta.package.clone()
        } else {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Flatpak")
                .to_string()
        };

        match flatpak::install_flatpak_file(&path) {
            Ok((true, mut log)) => {
                if !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str("\n✔ AIOS: Flatpak installation completed successfully.\n");
                self.logs = log;
                self.last_success = Some(true);
                self.status = format!(
                    "Flatpak '{}' installed successfully. Press Enter or 'q' to close.",
                    display_name
                );
                self.mode = UiMode::Done;
            }
            Ok((false, mut log)) => {
                if !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str("\n✘ AIOS: Flatpak installation finished with errors. See above.\n");
                self.logs = log;
                self.last_success = Some(false);
                self.status = "Flatpak install finished with errors. Press Enter or 'q' to close."
                    .to_string();
                self.mode = UiMode::Done;
            }
            Err(e) => {
                let mut log = format!("Flatpak installer crashed:\n{e}\n");
                log.push_str("\n✘ AIOS: Flatpak installer crashed. See error above.\n");
                self.logs = log;
                self.last_success = Some(false);
                self.status =
                    "Flatpak installer crashed – press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
        }
    }
}

    fn install_appimage(&mut self) {
        self.mode = UiMode::Installing;
        self.status = "Installing AppImage… please wait.".to_string();
        self.logs.clear();
        self.install_spinner = Spinner::default();

        let path = match &self.file {
            Some(p) => p.clone(),
            None => {
                self.logs
                    .push_str("✘ Internal error: AppImage install requested but no file set.\n");
                self.last_success = Some(false);
                self.status = "Installer internal error. Press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
                return;
            }
        };

        let display_name = if !self.meta.package.is_empty() {
            self.meta.package.clone()
        } else {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("AppImage")
                .to_string()
        };

        match appimage::install_appimage_file(&path, &display_name) {
            Ok((true, mut log)) => {
                if !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str("\n✔ AIOS: AppImage installation completed successfully.\n");
                self.logs = log;
                self.last_success = Some(true);
                self.status =
                    "AppImage installed successfully. Press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
            }
            Ok((false, mut log)) => {
                if !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str("\n✘ AIOS: AppImage installation finished with errors. See above.\n");
                self.logs = log;
                self.last_success = Some(false);
                self.status = "AppImage install finished with errors. Press Enter or 'q' to close."
                    .to_string();
                self.mode = UiMode::Done;
            }
            Err(e) => {
                let mut log = format!("AppImage installer crashed:\n{e}\n");
                log.push_str("\n✘ AIOS: AppImage installer crashed. See error above.\n");
                self.logs = log;
                self.last_success = Some(false);
                self.status =
                    "AppImage installer crashed – press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
            }
        }
    }

    fn install_wine_exe(&mut self) {
        self.mode = UiMode::Installing;
        self.status = "Running Windows installer via Wine… please wait.".to_string();
        self.logs.clear();
        self.install_spinner = Spinner::default();

        let path = match &self.file {
            Some(p) => p.clone(),
            None => {
                self.logs
                    .push_str("✘ Internal error: Wine install requested but no file set.\n");
                self.last_success = Some(false);
                self.status = "Installer internal error. Press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
                return;
            }
        };

        let display_name = if !self.meta.package.is_empty() {
            self.meta.package.clone()
        } else {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("WindowsApp")
                .to_string()
        };

        let mut cfg = WineConfig::default();
        cfg.app_name = Some(display_name.clone());

        match wine::install_with_wine(&path, &cfg) {
            Ok(res) => {
                let mut log = String::new();
                if let Some(ver) = res.wine_version {
                    log.push_str(&format!("Wine version: {ver}\n"));
                }
                log.push_str(&format!("WINEPREFIX:  {}\n\n", res.prefix_used.display()));
                log.push_str(&res.output);

                if let Some(lp) = res.log_path {
                    log.push_str(&format!("\nLog saved to: {}\n", lp.display()));
                }

                match res.status {
                    WineInstallStatus::Succeeded => {
                        log.push_str("\n✔ AIOS: Wine installer completed successfully.\n");
                        self.status = format!(
                            "Windows app '{}' installed (via Wine). Press Enter or 'q' to close.",
                            display_name
                        );
                        self.last_success = Some(true);
                    }
                    WineInstallStatus::Failed => {
                        log.push_str(
                            "\n✘ AIOS: Wine installation finished with errors. See above.\n",
                        );
                        self.status = "Wine install finished with errors. Press Enter or 'q' to close."
                            .to_string();
                        self.last_success = Some(false);
                    }
                    WineInstallStatus::Aborted => {
                        log.push_str("\nℹ AIOS: Wine installer aborted.\n");
                        self.status =
                            "Wine installer was aborted. Press Enter or 'q' to close.".to_string();
                        self.last_success = Some(false);
                    }
                }

                self.logs = log;
                self.mode = UiMode::Done;
            }
            Err(e) => {
                let mut log = format!("Wine installer crashed:\n{e}\n");
                log.push_str("\n✘ AIOS: Wine installer crashed. See error above.\n");
                self.logs = log;
                self.last_success = Some(false);
                self.status = "Wine installer crashed – press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
            }
        }
    }

    pub fn run_install_with_password(&mut self) {
        let pwd = self.sudo_buffer.clone();
        if pwd.is_empty() {
            self.sudo_error = Some("Password cannot be empty".to_string());
            return;
        }

        if self.install_target.is_empty() {
            self.sudo_error = Some("No install target set.".to_string());
            return;
        }

        self.mode = UiMode::Installing;
        self.status = "Installing package… please wait.".to_string();
        self.logs.clear();
        self.install_spinner = Spinner::default();

        match install_pipeline_with_password(&self.install_target, &pwd) {
            Ok((true, mut log)) => {
                if !log.ends_with('\n') {
                    log.push('\n');
                }

                // Try to create a TUI launcher for this package.
                let pkg_name = if let Some(pkg) = &self.apt_package_name {
                    pkg.clone()
                } else if !self.meta.package.is_empty() {
                    self.meta.package.clone()
                } else {
                    String::new()
                };

                if !pkg_name.is_empty() {
                    let display = if !self.meta.package.is_empty() {
                        self.meta.package.clone()
                    } else {
                        pkg_name.clone()
                    };

                    match desktop::create_terminal_launcher(&pkg_name, &display) {
                        Ok(path) => {
                            log.push_str(&format!(
                                "✔ AIOS: Created TUI launcher at: {}\n",
                                path.display()
                            ));
                            self.status = format!(
                                "Installed successfully. Launcher created for '{}'. Press Enter or 'q' to close.",
                                display
                            );
                        }
                        Err(e) => {
                            if e.kind() == io::ErrorKind::AlreadyExists {
                                log.push_str(&format!(
                                    "ℹ AIOS: Package '{}' already provides a .desktop entry; not creating another.\n",
                                    pkg_name
                                ));
                                self.status = format!(
                                    "Installed successfully. '{}' already had a launcher. Press Enter or 'q' to close.",
                                    display
                                );
                            } else {
                                log.push_str(&format!(
                                    "✘ AIOS: Failed to create launcher for {}: {e}\n",
                                    pkg_name
                                ));
                                self.status = format!(
                                    "Installed successfully, but could not create launcher for '{}'. \
You can still run it from the terminal.",
                                    display
                                );
                            }
                        }
                    }
                } else {
                    // No package name known (weird edge case)
                    self.status =
                        "Installed successfully, but AIOS could not determine the package name for launcher."
                            .to_string();
                }

                log.push_str("\n✔ AIOS: Installation completed successfully.\n");
                self.logs = log;
                self.last_success = Some(true);
                self.mode = UiMode::Done;
            }
            Ok((false, mut log)) => {
                if !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str("\n✘ AIOS: Installation finished with errors. See above.\n");
                self.logs = log;
                self.last_success = Some(false);
                self.status =
                    "Install finished with errors. Press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
            }
            Err(e) => {
                let mut log = format!("Installer crashed:\n{e}\n");
                log.push_str("\n✘ AIOS: Installer crashed. See error above.\n");
                self.logs = log;
                self.last_success = Some(false);
                self.status = "Installer crashed – press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
            }
        }

        // clear password after use
        self.sudo_buffer.clear();
        self.sudo_error = None;
    }

    fn install_tarball(&mut self) {
        self.mode = UiMode::Installing;
        self.status = "Installing tarball… please wait.".to_string();
        self.logs.clear();
        self.install_spinner = Spinner::default();

        let path = match &self.file {
            Some(p) => p.clone(),
            None => {
                self.logs
                    .push_str("✘ Internal error: Tarball install requested but no file set.\n");
                self.last_success = Some(false);
                self.status = "Installer internal error. Press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
                return;
            }
        };

        let app_id = if !self.meta.package.is_empty() {
            self.meta.package.clone()
        } else {
            path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("tarapp")
                .to_string()
        };

        match tarball::install_tarball(&path, &app_id) {
            Ok((true, mut log)) => {
                if !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str("\n✔ AIOS: Tarball installation completed successfully.\n");
                self.logs = log;
                self.last_success = Some(true);
                self.status = format!(
                    "Installed tarball app '{}'. Press Enter or 'q' to close.",
                    app_id
                );
                self.mode = UiMode::Done;
            }
            Ok((false, mut log)) => {
                if !log.ends_with('\n') {
                    log.push('\n');
                }
                log.push_str("\n✘ AIOS: Tarball installation finished with errors. See above.\n");
                self.logs = log;
                self.last_success = Some(false);
                self.status = "Tarball install finished with errors. Press Enter or 'q' to close."
                    .to_string();
                self.mode = UiMode::Done;
            }
            Err(e) => {
                let mut log = format!("Tarball installer crashed:\n{e}\n");
                log.push_str("\n✘ AIOS: Tarball installer crashed. See error above.\n");
                self.logs = log;
                self.last_success = Some(false);
                self.status =
                    "Tarball installer crashed – press Enter or 'q' to close.".to_string();
                self.mode = UiMode::Done;
            }
        }
    }
}
