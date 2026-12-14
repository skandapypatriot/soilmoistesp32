use crate::models::measurement::Measurement;
use crate::models::settings::AppPreferences;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct LocalStore {
    base_dir: PathBuf,
}

impl LocalStore {
    pub fn new() -> Self {
        let base_dir = resolve_base_dir();
        Self { base_dir }
    }

    #[allow(dead_code)]
    pub fn with_base_dir(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    pub fn config_path(&self) -> PathBuf {
        self.base_dir.join("soilsense-config.json")
    }

    pub fn history_path(&self) -> PathBuf {
        self.base_dir.join("soilsense-history.json")
    }

    pub fn load_preferences(&self) -> AppPreferences {
        let path = self.config_path();
        match fs::read_to_string(&path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => AppPreferences::default(),
        }
    }

    pub fn save_preferences(&self, prefs: &AppPreferences) -> Result<(), String> {
        self.ensure_dir()?;
        let json = serde_json::to_string_pretty(prefs).map_err(|e| e.to_string())?;
        atomic_write(&self.config_path(), json.as_bytes())
    }

    pub fn load_history(&self) -> Vec<Measurement> {
        let path = self.history_path();
        match fs::read_to_string(&path) {
            Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    }

    pub fn save_history(&self, history: &[Measurement]) -> Result<(), String> {
        self.ensure_dir()?;
        let json = serde_json::to_string_pretty(history).map_err(|e| e.to_string())?;
        atomic_write(&self.history_path(), json.as_bytes())
    }

    pub fn append_measurement(
        &self,
        history: &mut Vec<Measurement>,
        m: Measurement,
        max_points: usize,
    ) -> Result<(), String> {
        history.push(m);
        if max_points > 0 && history.len() > max_points {
            let excess = history.len() - max_points;
            history.drain(0..excess);
        }
        self.save_history(history)
    }

    pub fn export_csv(&self, history: &[Measurement], path: &Path) -> Result<(), String> {
        let mut wtr =
            csv::Writer::from_path(path).map_err(|e| format!("CSV create failed: {e}"))?;
        wtr.write_record([
            "timestamp",
            "moisture_percent",
            "raw_adc",
            "status",
            "valid",
        ])
        .map_err(|e| format!("CSV write failed: {e}"))?;
        for m in history {
            wtr.write_record([
                m.timestamp.clone(),
                m.moisture_percent.to_string(),
                m.raw_adc.to_string(),
                m.status.label().to_string(),
                m.valid.to_string(),
            ])
            .map_err(|e| format!("CSV write failed: {e}"))?;
        }
        wtr.flush().map_err(|e| format!("CSV flush failed: {e}"))?;
        Ok(())
    }

    fn ensure_dir(&self) -> Result<(), String> {
        fs::create_dir_all(&self.base_dir)
            .map_err(|e| format!("Failed to create data dir {}: {e}", self.base_dir.display()))
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    let mut f =
        fs::File::create(&tmp).map_err(|e| format!("Failed to write {}: {e}", tmp.display()))?;
    f.write_all(bytes)
        .map_err(|e| format!("Failed to write {}: {e}", tmp.display()))?;
    f.sync_all().ok();
    fs::rename(&tmp, path).map_err(|e| format!("Failed to rename {}: {e}", path.display()))?;
    Ok(())
}

fn resolve_base_dir() -> PathBuf {
    // Portable mode: prefer directory next to executable when writable.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let probe = dir.join(".soilsense-write-probe");
            if fs::write(&probe, b"ok").is_ok() {
                let _ = fs::remove_file(&probe);
                return dir.to_path_buf();
            }
        }
    }
    // Fallback: platform-local data dir.
    if let Some(dir) = dirs_like_local() {
        return dir.join("SoilSense");
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn dirs_like_local() -> Option<PathBuf> {
    // Avoid extra dependencies; use env vars.
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("LOCALAPPDATA") {
            return Some(PathBuf::from(appdata));
        }
        if let Ok(profile) = std::env::var("USERPROFILE") {
            return Some(PathBuf::from(profile).join("AppData").join("Local"));
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            return Some(PathBuf::from(xdg));
        }
        if let Ok(home) = std::env::var("HOME") {
            return Some(PathBuf::from(home).join(".local").join("share"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::measurement::SensorStatus;

    #[test]
    fn history_roundtrip() {
        let dir = std::env::temp_dir().join(format!("soilsense-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = LocalStore::with_base_dir(dir.clone());
        let mut history = Vec::new();
        let m = Measurement::now(42, 2500, SensorStatus::Ok, true);
        store.append_measurement(&mut history, m, 500).unwrap();
        let loaded = store.load_history();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].moisture_percent, 42);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn csv_export() {
        let dir = std::env::temp_dir().join(format!("soilsense-csv-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let store = LocalStore::with_base_dir(dir.clone());
        let history = vec![Measurement::now(10, 3000, SensorStatus::Dry, true)];
        let path = dir.join("out.csv");
        store.export_csv(&history, &path).unwrap();
        let s = fs::read_to_string(&path).unwrap();
        assert!(s.contains("moisture_percent"));
        assert!(s.contains("10"));
        let _ = fs::remove_dir_all(&dir);
    }
}
