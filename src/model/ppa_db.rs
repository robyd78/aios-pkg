use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

const DB_FILE: &str = ".local/share/aios-pkg/ppa_db.json";

fn db_path() -> PathBuf {
    let home = std::env::var("HOME").expect("HOME not set");
    PathBuf::from(home).join(DB_FILE)
}

fn now_timestamp() -> String {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    ts.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PpaEntry {
    pub id: String,
    pub source_value: String,
    pub enabled: bool,
    pub added_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AttributionKind {
    ExplicitInstallFromPpa,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PpaPackageProvenance {
    pub package_name: String,
    pub installed_version: String,
    pub source_value: String,
    pub attribution_kind: AttributionKind,
    pub recorded_at: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PpaDb {
    pub ppas: Vec<PpaEntry>,
    pub provenance: Vec<PpaPackageProvenance>,
}

impl PpaDb {
    pub fn load() -> Self {
        let path = db_path();
        if let Ok(data) = fs::read_to_string(&path) {
            serde_json::from_str(&data).unwrap_or_default()
        } else {
            PpaDb::default()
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

    pub fn upsert_source(&mut self, source_value: &str) {
        let id = source_value.to_string();
        if let Some(idx) = self.ppas.iter().position(|p| p.id == id) {
            self.ppas[idx].source_value = source_value.to_string();
            self.ppas[idx].enabled = true;
        } else {
            self.ppas.push(PpaEntry {
                id,
                source_value: source_value.to_string(),
                enabled: true,
                added_at: now_timestamp(),
            });
        }
    }

    pub fn remove(&mut self, id: &str) {
        self.ppas.retain(|p| p.id != id);
    }

    pub fn record_provenance(
        &mut self,
        package_name: &str,
        installed_version: &str,
        source_value: &str,
    ) {
        if let Some(idx) = self
            .provenance
            .iter()
            .position(|p| p.package_name == package_name && p.source_value == source_value)
        {
            self.provenance[idx].installed_version = installed_version.to_string();
            self.provenance[idx].recorded_at = now_timestamp();
            return;
        }
        self.provenance.push(PpaPackageProvenance {
            package_name: package_name.to_string(),
            installed_version: installed_version.to_string(),
            source_value: source_value.to_string(),
            attribution_kind: AttributionKind::ExplicitInstallFromPpa,
            recorded_at: now_timestamp(),
        });
    }
}
