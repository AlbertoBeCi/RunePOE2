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
    pub hotkey_scan: String,
    pub hotkey_refresh: String,
    pub hotkey_update: String,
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
            hotkey_scan: "F7".to_string(),
            hotkey_refresh: "F9".to_string(),
            hotkey_update: "F10".to_string(),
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
        let _ = default_cfg.save();
        default_cfg
    }

    pub fn save(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Error serializando config: {e}"))?;
        fs::write(config_path(), json).map_err(|e| format!("Error guardando config.json: {e}"))
    }
}

pub fn parse_vk(name: &str) -> Option<u32> {
    let n = name.trim().to_ascii_uppercase();
    match n.as_str() {
        "F1" => Some(0x70),
        "F2" => Some(0x71),
        "F3" => Some(0x72),
        "F4" => Some(0x73),
        "F5" => Some(0x74),
        "F6" => Some(0x75),
        "F7" => Some(0x76),
        "F8" => Some(0x77),
        "F9" => Some(0x78),
        "F10" => Some(0x79),
        "F11" => Some(0x7A),
        "F12" => Some(0x7B),
        "INSERT" => Some(0x2D),
        "DELETE" => Some(0x2E),
        "HOME" => Some(0x24),
        "END" => Some(0x23),
        "PAGEUP" => Some(0x21),
        "PAGEDOWN" => Some(0x22),
        "PAUSE" => Some(0x13),
        _ => {
            if let Some(rest) = n.strip_prefix("NUMPAD") {
                if let Ok(d) = rest.parse::<u32>() {
                    if d <= 9 {
                        return Some(0x60 + d);
                    }
                }
            }
            if n.len() == 1 {
                let b = n.as_bytes()[0];
                if b.is_ascii_uppercase() || b.is_ascii_digit() {
                    return Some(b as u32);
                }
            }
            None
        }
    }
}

pub fn vk_to_name(vk: u32) -> Option<String> {
    match vk {
        0x70..=0x7B => Some(format!("F{}", vk - 0x70 + 1)),
        0x41..=0x5A | 0x30..=0x39 => Some((vk as u8 as char).to_string()),
        0x60..=0x69 => Some(format!("Numpad{}", vk - 0x60)),
        0x2D => Some("Insert".to_string()),
        0x2E => Some("Delete".to_string()),
        0x24 => Some("Home".to_string()),
        0x23 => Some("End".to_string()),
        0x21 => Some("PageUp".to_string()),
        0x22 => Some("PageDown".to_string()),
        0x13 => Some("Pause".to_string()),
        _ => None,
    }
}

pub const MOD_FLAG_ALT: u32 = 0x0001;
pub const MOD_FLAG_CTRL: u32 = 0x0002;
pub const MOD_FLAG_SHIFT: u32 = 0x0004;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub modifiers: u32,
    pub vk: u32,
}

pub fn parse_hotkey(spec: &str) -> Option<ParsedHotkey> {
    let parts: Vec<&str> = spec
        .split('+')
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }

    let mut modifiers = 0u32;
    for &part in &parts[..parts.len() - 1] {
        match part.to_ascii_uppercase().as_str() {
            "CTRL" | "CONTROL" => modifiers |= MOD_FLAG_CTRL,
            "ALT" => modifiers |= MOD_FLAG_ALT,
            "SHIFT" => modifiers |= MOD_FLAG_SHIFT,
            _ => return None,
        }
    }

    let vk = parse_vk(parts[parts.len() - 1])?;
    Some(ParsedHotkey { modifiers, vk })
}

pub fn format_hotkey(ctrl: bool, alt: bool, shift: bool, vk: u32) -> Option<String> {
    let key = vk_to_name(vk)?;
    let mut parts = Vec::new();
    if ctrl {
        parts.push("Ctrl");
    }
    if alt {
        parts.push("Alt");
    }
    if shift {
        parts.push("Shift");
    }
    parts.push(&key);
    Some(parts.join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vk_round_trip_and_defaults() {
        let cfg = Config::default();
        assert_eq!(cfg.hotkey_scan, "F7");
        assert_eq!(cfg.hotkey_refresh, "F9");
        assert_eq!(cfg.hotkey_update, "F10");

        for name in ["F1", "F7", "F12", "K", "5", "Numpad4", "Insert", "Home"] {
            let vk = parse_vk(name).expect("should parse vk");
            assert_eq!(vk_to_name(vk).as_deref(), Some(name));
        }
        assert!(parse_vk("InvalidKey").is_none());

        let hk = parse_hotkey("Ctrl+E").expect("parse Ctrl+E");
        assert_eq!(hk.modifiers, MOD_FLAG_CTRL);
        assert_eq!(hk.vk, b'E' as u32);
        assert_eq!(format_hotkey(true, false, false, hk.vk).as_deref(), Some("Ctrl+E"));

        let hk2 = parse_hotkey("Ctrl+Shift+F7").expect("parse Ctrl+Shift+F7");
        assert_eq!(hk2.modifiers, MOD_FLAG_CTRL | MOD_FLAG_SHIFT);
        assert_eq!(hk2.vk, 0x76);
        assert_eq!(
            format_hotkey(true, false, true, hk2.vk).as_deref(),
            Some("Ctrl+Shift+F7")
        );

        let hk3 = parse_hotkey("Alt+D").expect("parse Alt+D");
        assert_eq!(hk3.modifiers, MOD_FLAG_ALT);
        assert_eq!(hk3.vk, b'D' as u32);
    }
}
