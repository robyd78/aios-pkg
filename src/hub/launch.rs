//! Hub launch/deep-link concepts.
//!
//! This module owns the structured launch target model so CLI parsing and
//! future trigger integrations do not devolve into ad hoc string handling in
//! the UI event loop.

use crate::{
    app::{App, UiMode},
    features::settings::SettingsCategory,
    hub::{
        router::TopTab,
        shell::{preview_selected_module, HubModule, ShellFocus},
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchPresentation {
    FullHub,
    Focused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchDestination {
    HubHome,
    Settings(SettingsCategory),
    PackageManager(TopTab),
    Usb,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaunchRequest {
    pub destination: LaunchDestination,
    pub presentation: LaunchPresentation,
}

impl Default for LaunchRequest {
    fn default() -> Self {
        Self {
            destination: LaunchDestination::HubHome,
            presentation: LaunchPresentation::FullHub,
        }
    }
}

impl LaunchDestination {
    pub fn from_cli_keyword(input: &str) -> Option<Self> {
        match input {
            "about" => Some(Self::Settings(SettingsCategory::About)),
            "wifi" => Some(Self::Settings(SettingsCategory::WiFi)),
            "display" => Some(Self::Settings(SettingsCategory::Display)),
            "update" => Some(Self::PackageManager(TopTab::Updates)),
            "usb" => Some(Self::Usb),
            _ => None,
        }
    }
}

pub fn apply_launch_request(app: &mut App, request: LaunchRequest) {
    match request.destination {
        LaunchDestination::HubHome => {
            preview_selected_module(app);
            app.shell.focus = ShellFocus::Hub;
            app.shell.sidebar_visible = true;
            app.status =
                "Hub ready. Settings is selected. Press → to enter the module.".to_string();
        }
        LaunchDestination::Settings(category) => {
            app.shell.selected_module = HubModule::Settings;
            app.shell.active_module = HubModule::Settings;
            app.shell.focus = ShellFocus::Tool;
            app.shell.sidebar_visible = matches!(request.presentation, LaunchPresentation::FullHub);
            app.settings.enter_category(category);
            app.status = format!("Opened Settings → {}.", category.label());
        }
        LaunchDestination::PackageManager(tab) => {
            app.shell.selected_module = HubModule::Installer;
            app.shell.active_module = HubModule::Installer;
            app.shell.focus = ShellFocus::Tool;
            app.shell.sidebar_visible = matches!(request.presentation, LaunchPresentation::FullHub);
            app.shell.current_tab = tab;
            match tab {
                TopTab::Install => {
                    app.mode = app.last_install_mode;
                    app.status = "Opened Package Manager → Install.".to_string();
                }
                TopTab::Apps => {
                    app.mode = UiMode::InstalledListLoading;
                    app.apps.system_loading_primed = true;
                    app.apps.system_cache_valid = false;
                    app.apps.list_index = 0;
                    app.apps.list_scroll = 0;
                    app.status = "Opened Package Manager → Apps.".to_string();
                }
                TopTab::Repos => {
                    app.mode = UiMode::ReposOverview;
                    app.status = "Opened Package Manager → Repos.".to_string();
                }
                TopTab::Updates => {
                    app.mode = UiMode::Updates;
                    app.status =
                        "Opened Package Manager → Updates. Press Enter or r to check for updates."
                            .to_string();
                }
                TopTab::Ppas => {
                    app.mode = UiMode::ReposList;
                    app.status = "Opened Package Manager → PPAs.".to_string();
                }
            }
        }
        LaunchDestination::Usb => {
            app.shell.selected_module = HubModule::UsbTool;
            app.shell.active_module = HubModule::UsbTool;
            app.shell.focus = ShellFocus::Tool;
            app.shell.sidebar_visible = matches!(request.presentation, LaunchPresentation::FullHub);
            app.usb.enter_module();
            app.status = "Opened AIOS USB.".to_string();
        }
    }
}
