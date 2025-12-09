use serde::{Deserialize, Serialize};

use crate::model::install_profile::{InstallProfile, InstallSource};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum BackendMeta {
    Apt { package_name: String },
    Deb { package_name: String },
    Flatpak { app_id: String },
    AppImage { app_id: String, stored_path: String },
    Tarball { app_id: String, install_root: String },
    Wine { app_id: String, prefix_path: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledApp {
    pub app_id: String,
    pub display_name: String,
    pub source: InstallSource,
    pub profile: InstallProfile,
    pub launcher_path: Option<String>,
    pub icon_path: Option<String>,
    pub meta: BackendMeta,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum UninstallAction {
    RunCommand {
        cmd: String,
        args: Vec<String>,
        needs_sudo: bool,
    },
    DeletePath {
        path: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UninstallPlan {
    pub app_id: String,
    pub steps: Vec<UninstallAction>,
}

impl InstalledApp {
    pub fn uninstall_plan(&self) -> UninstallPlan {
        let mut steps = Vec::new();

        match &self.meta {
            BackendMeta::Apt { package_name } | BackendMeta::Deb { package_name } => {
                steps.push(UninstallAction::RunCommand {
                    cmd: "apt-get".into(),
                    args: vec![
                        "remove".into(),
                        "--purge".into(),
                        "-y".into(),
                        package_name.clone(),
                    ],
                    needs_sudo: true,
                });
            }
            BackendMeta::Flatpak { app_id } => {
                steps.push(UninstallAction::RunCommand {
                    cmd: "flatpak".into(),
                    args: vec!["uninstall".into(), "--user".into(), "-y".into(), app_id.clone()],
                    needs_sudo: false,
                });
            }
            BackendMeta::AppImage { stored_path, .. } => {
                steps.push(UninstallAction::DeletePath {
                    path: stored_path.clone(),
                });
            }
            BackendMeta::Tarball { install_root, .. } => {
                steps.push(UninstallAction::DeletePath {
                    path: install_root.clone(),
                });
            }
            BackendMeta::Wine { prefix_path, .. } => {
                steps.push(UninstallAction::DeletePath {
                    path: prefix_path.clone(),
                });
            }
        }

        if let Some(launcher) = &self.launcher_path {
            steps.push(UninstallAction::DeletePath {
                path: launcher.clone(),
            });
        }

        if let Some(icon) = &self.icon_path {
            steps.push(UninstallAction::DeletePath {
                path: icon.clone(),
            });
        }

        UninstallPlan {
            app_id: self.app_id.clone(),
            steps,
        }
    }
}
