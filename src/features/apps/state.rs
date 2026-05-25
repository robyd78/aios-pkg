//! Apps-owned state concepts.

use std::path::PathBuf;

use crate::{app::UiMode, model::installed_app::InstalledApp};

#[derive(Debug, Clone)]
pub struct DiscoveredApp {
    pub name: String,
    pub exec: Option<String>,
    pub desktop_path: PathBuf,
    pub package_name: Option<String>,
    pub source: DiscoveredSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoveredSource {
    SystemPackage,
    Flatpak,
    AppImage,
    LocalDesktop,
}

#[derive(Debug, Clone)]
pub struct AppsState {
    pub list_index: usize,
    pub list_scroll: usize,
    pub list_len: usize,
    pub list_return_mode: UiMode,
    pub pending_uninstall: Option<InstalledApp>,
    pub managed_cache: Vec<InstalledApp>,
    pub managed_cache_valid: bool,
    pub system_cache: Vec<DiscoveredApp>,
    pub system_cache_valid: bool,
    pub system_loading_primed: bool,
}

impl AppsState {
    pub fn new(list_return_mode: UiMode) -> Self {
        Self {
            list_index: 0,
            list_scroll: 0,
            list_len: 0,
            list_return_mode,
            pending_uninstall: None,
            managed_cache: Vec::new(),
            managed_cache_valid: false,
            system_cache: Vec::new(),
            system_cache_valid: false,
            system_loading_primed: false,
        }
    }
}
