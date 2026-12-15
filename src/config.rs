use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub league: String,
    pub refresh_interval_secs: u64,
    pub scan_interval_ms: u64,
    pub primary_currency: String,
    pub only_when_poe2_focused: bool,
    pub overlay_offset_x: i32,
    pub overlay_alpha: u8,
    pub debug_ocr: bool,
    pub auto_update: bool,
    pub update_repo: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            league: "auto".to_string(),
            refresh_interval_secs: 7200,
            scan_interval_ms: 500,
            primary_currency: "exalted".to_string(),
            only_when_poe2_focused: true,
            overlay_offset_x: 18,
            overlay_alpha: 235,
            debug_ocr: false,
            auto_update: true,
            update_repo: crate::updater::DEFAULT_REPO.to_string(),
        }
    }
}

pub fn app_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            // If running from target/release or target/debug, prefer CWD if Cargo.toml exists there
            if let Ok(cwd) = std::env::current_dir() {
                if cwd.join("Cargo.toml").exists() {
                    return cwd;
                }
            }
            return parent.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn config_path() -> PathBuf {
    app_dir().join("config.json")
}

pub fn cache_path() -> PathBuf {
    app_dir().join("prices_cache.json")
}

impl Config {
    pub fn load_or_create() -> Self {
        let path = config_path();
        if path.exists() {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(cfg) = serde_json::from_str::<Config>(&raw) {
                    return cfg;
                }
            }
        }
        let default_cfg = Self::default();
        if let Ok(json) = serde_json::to_string_pretty(&default_cfg) {
            let _ = fs::write(&path, json);
        }
        default_cfg
    }
}
