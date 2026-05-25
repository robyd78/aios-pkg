//! Intent preference persistence for App Shortcuts.
//!
//! Preferred app selections are stored independently from compositor bindings
//! so later binding/application phases can remain separate concerns.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::services::intent_launcher::{intent_definition, AppIntentId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreferredIntentApp {
    pub desktop_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SavedIntentTarget {
    Desktop {
        desktop_path: PathBuf,
    },
    Unsupported {
        target_type: String,
        desktop_path: Option<PathBuf>,
    },
}

#[derive(Debug, Default, Clone)]
pub struct IntentPreferences {
    pub intents: BTreeMap<AppIntentId, PreferredIntentApp>,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct IntentPrefsService;

#[derive(Debug, Default, Serialize, Deserialize)]
struct IntentPrefsFile {
    #[serde(default)]
    intents: BTreeMap<String, StoredIntentTarget>,
    #[serde(default)]
    bindings: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredIntentTarget {
    target_type: String,
    desktop_path: String,
}

impl IntentPrefsService {
    pub fn config_path(&self) -> PathBuf {
        default_config_path()
    }

    pub fn load(&self) -> Result<IntentPreferences, String> {
        Self::load_from_path(&self.config_path())
    }

    pub fn save_preferred_app(
        &self,
        intent: AppIntentId,
        desktop_path: &Path,
    ) -> Result<(), String> {
        Self::save_preferred_app_at_path(&self.config_path(), intent, desktop_path)
    }

    pub fn load_from_path(path: &Path) -> Result<IntentPreferences, String> {
        if !path.exists() {
            return Ok(IntentPreferences::default());
        }

        let data = fs::read_to_string(path)
            .map_err(|err| format!("Could not read shortcut preferences: {err}"))?;
        let parsed = toml::from_str::<IntentPrefsFile>(&data)
            .map_err(|err| format!("Could not parse shortcut preferences: {err}"))?;
        let mut intents = BTreeMap::new();

        for (stable_id, target) in parsed.intents {
            let Some(intent) = intent_definition(&stable_id) else {
                continue;
            };
            if target.target_type != "desktop" || target.desktop_path.trim().is_empty() {
                continue;
            }
            intents.insert(
                intent.id,
                PreferredIntentApp {
                    desktop_path: PathBuf::from(target.desktop_path),
                },
            );
        }

        Ok(IntentPreferences { intents })
    }

    pub fn load_saved_target_at_path(
        path: &Path,
        stable_id: &str,
    ) -> Result<Option<SavedIntentTarget>, String> {
        if !path.exists() {
            return Ok(None);
        }

        let data = fs::read_to_string(path)
            .map_err(|err| format!("Could not read shortcut preferences: {err}"))?;
        let parsed = toml::from_str::<IntentPrefsFile>(&data)
            .map_err(|err| format!("Could not parse shortcut preferences: {err}"))?;
        let Some(target) = parsed.intents.get(stable_id) else {
            return Ok(None);
        };
        let desktop_path = if target.desktop_path.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(target.desktop_path.clone()))
        };

        if target.target_type == "desktop" {
            let Some(desktop_path) = desktop_path else {
                return Ok(None);
            };
            Ok(Some(SavedIntentTarget::Desktop { desktop_path }))
        } else {
            Ok(Some(SavedIntentTarget::Unsupported {
                target_type: target.target_type.clone(),
                desktop_path,
            }))
        }
    }

    pub fn save_preferred_app_at_path(
        path: &Path,
        intent: AppIntentId,
        desktop_path: &Path,
    ) -> Result<(), String> {
        let mut parsed = if path.exists() {
            let data = fs::read_to_string(path)
                .map_err(|err| format!("Could not read shortcut preferences: {err}"))?;
            toml::from_str::<IntentPrefsFile>(&data)
                .map_err(|err| format!("Could not parse shortcut preferences: {err}"))?
        } else {
            IntentPrefsFile::default()
        };

        let Some(definition) = intent_definition(intent.stable_id()) else {
            return Err("Unknown shortcut intent.".to_string());
        };

        parsed.intents.insert(
            definition.stable_id.to_string(),
            StoredIntentTarget {
                target_type: "desktop".to_string(),
                desktop_path: desktop_path.to_string_lossy().to_string(),
            },
        );

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|err| format!("Could not create shortcut config directory: {err}"))?;
        }
        let body = toml::to_string_pretty(&parsed)
            .map_err(|err| format!("Could not serialize shortcut preferences: {err}"))?;
        fs::write(path, body).map_err(|err| format!("Could not write shortcut preferences: {err}"))
    }
}

pub fn default_config_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("aios").join("hub-shortcuts.toml")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn round_trips_preferred_app_choice() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("hub-shortcuts.toml");
        let desktop_path = PathBuf::from("/usr/share/applications/brave-browser.desktop");

        IntentPrefsService::save_preferred_app_at_path(&path, AppIntentId::Browser, &desktop_path)
            .unwrap();

        let loaded = IntentPrefsService::load_from_path(&path).unwrap();
        assert_eq!(
            loaded
                .intents
                .get(&AppIntentId::Browser)
                .map(|pref| pref.desktop_path.clone()),
            Some(desktop_path)
        );
    }

    #[test]
    fn ignores_unknown_or_invalid_intent_entries() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("hub-shortcuts.toml");
        fs::write(
            &path,
            r#"
[intents.unknown]
target_type = "desktop"
desktop_path = "/tmp/unknown.desktop"

[intents.browser]
target_type = "desktop"
desktop_path = "/usr/share/applications/firefox.desktop"

[intents.files]
target_type = "hub_launch"
desktop_path = ""
"#,
        )
        .unwrap();

        let loaded = IntentPrefsService::load_from_path(&path).unwrap();
        assert!(loaded.intents.contains_key(&AppIntentId::Browser));
        assert!(!loaded.intents.contains_key(&AppIntentId::Files));
        assert_eq!(loaded.intents.len(), 1);
    }
}
