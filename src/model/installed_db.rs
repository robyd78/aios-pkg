use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::installed_app::InstalledApp;

const DB_FILE: &str = ".local/share/aios-pkg/installed_apps.json";

fn db_path() -> PathBuf {
    let home = std::env::var("HOME").expect("HOME not set");
    PathBuf::from(home).join(DB_FILE)
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct InstalledDb {
    pub apps: Vec<InstalledApp>,
}

impl InstalledDb {
    pub fn load() -> Self {
        let path = db_path();
        if let Ok(data) = fs::read_to_string(&path) {
            serde_json::from_str(&data).unwrap_or_default()
        } else {
            InstalledDb::default()
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = db_path();
        let parent = path.parent().unwrap();
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp_path = path.with_extension("tmp");
        fs::write(&tmp_path, json).map_err(|e| e.to_string())?;
        fs::rename(&tmp_path, &path).map_err(|e| e.to_string())
    }

    pub fn upsert(&mut self, app: InstalledApp) {
        if let Some(idx) = self.apps.iter().position(|a| a.app_id == app.app_id) {
            self.apps[idx] = app;
        } else {
            self.apps.push(app);
        }
    }

    pub fn remove(&mut self, app_id: &str) {
        self.apps.retain(|a| a.app_id != app_id);
    }
}
