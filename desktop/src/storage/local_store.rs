//! Portable local storage: config + per-node history files next to the
//! executable when writable, else the platform local-data folder.
//!
//! Files (all JSON, next to the exe when possible):
//! - `soilsense-config.json`            app preferences + known nodes (v2)
//! - `soilsense-history-<nodeId>.json`  measurement history per node
//!
//! Legacy v1 files (`soilsense-config.json` with bare preferences and a flat
//! `soilsense-history.json`) are migrated on load; the old history file is
//! renamed to `*.migrated` instead of being deleted.

use crate::storage::config::{AppConfig, AppPreferences};
use crate::telemetry::reading::Reading;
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

    fn legacy_history_path(&self) -> PathBuf {
        self.base_dir.join("soilsense-history.json")
    }

    pub fn history_path(&self, node_id: &str) -> PathBuf {
        self.base_dir.join(format!(
            "soilsense-history-{}.json",
            sanitize_node_id(node_id)
        ))
    }

    // ---- Config -------------------------------------------------------------

    /// Load the app config. Migrates a legacy v1 preferences file when the
    /// current format cannot be parsed.
    pub fn load_config(&self) -> AppConfig {
        let path = self.config_path();
        if let Ok(s) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<AppConfig>(&s) {
                return cfg;
            }
            // Legacy v1: bare AppPreferences JSON in the same file.
            if let Ok(prefs) = serde_json::from_str::<AppPreferences>(&s) {
                let mut cfg = AppConfig::new();
                cfg.prefs = prefs;
                return cfg;
            }
            // Unparseable: keep defaults but do not clobber the file yet.
            return AppConfig::new();
        }
        AppConfig::new()
    }

    pub fn save_config(&self, config: &AppConfig) -> Result<(), String> {
        self.ensure_dir()?;
        let json = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
        atomic_write(&self.config_path(), json.as_bytes())
    }

    // ---- History --------------------------------------------------------------

    /// Load per-node histories and migrate a legacy flat history file.
    ///
    /// Legacy entries (no `nodeId`) are assigned to `fallback_node` when
    /// provided, otherwise to the `legacy` bucket. The old file is renamed to
    /// `soilsense-history.json.migrated`.
    pub fn load_histories(&self, fallback_node: Option<&str>) -> Vec<(String, Vec<Reading>)> {
        let mut out: Vec<(String, Vec<Reading>)> = Vec::new();

        // Per-node files for nodes referenced by the config plus any history
        // files already present on disk.
        if let Ok(entries) = fs::read_dir(&self.base_dir) {
            let mut names: Vec<String> = entries
                .filter_map(|e| e.ok())
                .filter_map(|e| e.file_name().into_string().ok())
                .collect();
            names.sort();
            for name in names {
                if let Some(rest) = name.strip_prefix("soilsense-history-") {
                    if let Some(id) = rest.strip_suffix(".json") {
                        if let Ok(s) = fs::read_to_string(self.base_dir.join(&name)) {
                            if let Ok(mut readings) = serde_json::from_str::<Vec<Reading>>(&s) {
                                for r in readings.iter_mut() {
                                    if r.node_id.is_none() {
                                        r.node_id = Some(id.to_string());
                                    }
                                }
                                out.push((id.to_string(), readings));
                            }
                        }
                    }
                }
            }
        }

        // Legacy flat history file.
        let legacy_path = self.legacy_history_path();
        if legacy_path.exists() {
            let migrated = match fs::read_to_string(&legacy_path)
                .map_err(|e| e.to_string())
                .and_then(|s| {
                    serde_json::from_str::<Vec<Reading>>(&s)
                        .map_err(|e| format!("invalid legacy history JSON: {e}"))
                }) {
                Ok(mut readings) => {
                    let target = fallback_node
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| "legacy".to_string());
                    for r in readings.iter_mut() {
                        r.node_id = Some(target.clone());
                    }
                    match out.iter_mut().find(|(id, _)| *id == target) {
                        Some((_, buf)) => buf.extend(readings),
                        None => out.push((target.clone(), readings)),
                    }
                    // Rename rather than delete so the user can inspect it.
                    fs::rename(
                        &legacy_path,
                        self.base_dir.join("soilsense-history.json.migrated"),
                    )
                    .map(|_| format!("migrated to {target}"))
                    .unwrap_or_else(|e| format!("migrated to {target} (rename failed: {e})"))
                }
                Err(e) => format!("kept aside ({e})"),
            };
            log::info!("Legacy history file {migrated}");
        }

        out
    }

    pub fn save_history(&self, node_id: &str, readings: &[Reading]) -> Result<(), String> {
        self.ensure_dir()?;
        let json = serde_json::to_string_pretty(readings).map_err(|e| e.to_string())?;
        atomic_write(&self.history_path(node_id), json.as_bytes())
    }

    pub fn clear_history(&self, node_id: &str) -> Result<(), String> {
        let path = self.history_path(node_id);
        if path.exists() {
            fs::remove_file(&path).map_err(|e| format!("Failed to remove history: {e}"))?;
        }
        Ok(())
    }

    /// Export readings (with node column) to CSV.
    pub fn export_csv(&self, rows: &[(&str, &Reading)], path: &Path) -> Result<(), String> {
        let mut wtr =
            csv::Writer::from_path(path).map_err(|e| format!("CSV create failed: {e}"))?;
        wtr.write_record([
            "node_id",
            "received_time",
            "moisture_percent",
            "raw_adc",
            "status",
            "valid",
        ])
        .map_err(|e| format!("CSV write failed: {e}"))?;
        for (node_id, r) in rows {
            wtr.write_record([
                node_id.to_string(),
                r.timestamp.clone(),
                r.moisture_percent.to_string(),
                r.raw_adc.to_string(),
                r.status.label().to_string(),
                r.valid.to_string(),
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

/// Node ids come from BLE addresses (hex), but sanitize defensively so the
/// value is always a safe file name.
pub fn sanitize_node_id(id: &str) -> String {
    let clean: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if clean.is_empty() {
        "unknown".to_string()
    } else {
        clean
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
    use crate::telemetry::reading::SensorStatus;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("soilsense-{}-{}", tag, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn reading(ms: u64, moisture: u8) -> Reading {
        let mut r = Reading::now(moisture, 2500, SensorStatus::Ok, true);
        r.received_ms = ms;
        r
    }

    #[test]
    fn config_roundtrip() {
        let dir = temp_dir("cfg");
        let store = LocalStore::with_base_dir(dir.clone());
        let mut cfg = AppConfig::new();
        cfg.upsert_discovered("AABBCCDDEEFF", "Node 1");
        store.save_config(&cfg).unwrap();
        let back = store.load_config();
        assert_eq!(back.nodes.len(), 1);
        assert_eq!(back.nodes[0].name, "Node 1");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_prefs_config_migrates() {
        let dir = temp_dir("legacy-prefs");
        let store = LocalStore::with_base_dir(dir.clone());
        fs::write(
            store.config_path(),
            r#"{"notifications_enabled":false,"max_history_points":100}"#,
        )
        .unwrap();
        let cfg = store.load_config();
        assert!(!cfg.prefs.notifications_enabled);
        assert_eq!(cfg.prefs.max_history_points, 100);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_roundtrip_per_node() {
        let dir = temp_dir("hist");
        let store = LocalStore::with_base_dir(dir.clone());
        store
            .save_history("node-a", &[reading(1, 42), reading(2, 43)])
            .unwrap();
        let loaded = store.load_histories(None);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].0, "node-a");
        assert_eq!(loaded[0].1.len(), 2);
        assert_eq!(loaded[0].1[0].moisture_percent, 42);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_flat_history_migrates_to_fallback_node() {
        let dir = temp_dir("legacy-hist");
        let store = LocalStore::with_base_dir(dir.clone());
        // Old flat file: entries without node_id/received_ms.
        fs::write(
            store.legacy_history_path(),
            r#"[{"timestamp":"2026-01-01T12:00:00+00:00","moisture_percent":50,"raw_adc":2000,"status":"ok","valid":true}]"#,
        )
        .unwrap();
        let loaded = store.load_histories(Some("NODE-1"));
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].0, "NODE-1");
        assert_eq!(loaded[0].1[0].node_id.as_deref(), Some("NODE-1"));
        // Legacy file renamed, not deleted.
        assert!(!store.legacy_history_path().exists());
        assert!(dir.join("soilsense-history.json.migrated").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn csv_export_includes_node_column() {
        let dir = temp_dir("csv");
        let store = LocalStore::with_base_dir(dir.clone());
        let r = reading(1, 10);
        let path = dir.join("out.csv");
        store.export_csv(&[("node-a", &r)], &path).unwrap();
        let s = fs::read_to_string(&path).unwrap();
        assert!(s.contains("node_id"));
        assert!(s.contains("node-a"));
        assert!(s.contains("10"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitize_node_id_is_safe() {
        assert_eq!(sanitize_node_id("AABBCCDDEEFF"), "AABBCCDDEEFF");
        assert_eq!(sanitize_node_id("../etc/passwd"), "etcpasswd");
        assert_eq!(sanitize_node_id(""), "unknown");
    }
}
