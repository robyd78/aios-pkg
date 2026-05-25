//! Installer-owned state concepts.
//!
//! These types remain consumed by the existing app runtime, but their ownership
//! now lives under `features/installer`.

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
pub struct PendingInstall {
    pub log: String,
    pub pkg_name: String,
    pub display: String,
}

#[derive(Debug, Clone, Default)]
pub struct InstallerState {
    pub install_target: String,
    pub package_name_input: String,
    pub apt_package_name: Option<String>,
    pub pending_install: Option<PendingInstall>,
    pub will_install: Vec<String>,
    pub missing_deps: Vec<String>,
    pub safe_to_install: bool,
}
