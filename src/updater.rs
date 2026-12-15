use reqwest::blocking::Client;
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_REPO: &str = "AlbertoBeCi/RunePOE2";

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

fn parse_semver(tag: &str) -> (u32, u32, u32) {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let core = clean.split('-').next().unwrap_or(clean);
    let mut parts = core.split('.');
    let maj = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let min = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let pat = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (maj, min, pat)
}

pub fn is_newer(remote: &str, local: &str) -> bool {
    parse_semver(remote) > parse_semver(local)
}

fn old_exe_path(exe: &std::path::Path) -> PathBuf {
    let mut os = exe.as_os_str().to_os_string();
    os.push(".old");
    PathBuf::from(os)
}

fn new_exe_path(exe: &std::path::Path) -> PathBuf {
    let mut os = exe.as_os_str().to_os_string();
    os.push(".new");
    PathBuf::from(os)
}

pub fn cleanup_old_binary() {
    if let Ok(exe) = std::env::current_exe() {
        let old = old_exe_path(&exe);
        if old.exists() {
            let _ = fs::remove_file(old);
        }
    }
}

/// Checks GitHub Releases for a newer version.
/// Returns `Ok(true)` if an update was applied and the new binary was spawned (caller should exit).
pub fn check_and_apply_update(repo: &str, auto_apply: bool) -> Result<bool, String> {
    let repo = repo.trim();
    if repo.is_empty() {
        return Ok(false);
    }

    let client = Client::builder()
        .user_agent(format!("RunePolle/{CURRENT_VERSION}"))
        .timeout(Duration::from_secs(6))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let resp = client
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("No se pudo consultar GitHub: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("GitHub API devolvió {}", resp.status()));
    }

    let release: GithubRelease = resp
        .json()
        .map_err(|e| format!("Error al leer release JSON: {e}"))?;

    if !is_newer(&release.tag_name, CURRENT_VERSION) {
        return Ok(false);
    }

    let asset = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("runepolle.exe"))
        .or_else(|| {
            release
                .assets
                .iter()
                .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
        })
        .ok_or_else(|| format!("La release {} no contiene archivo .exe", release.tag_name))?;

    if !auto_apply {
        println!(
            "[Update] Nueva versión disponible: {} (actual: v{}). Descarga: {}",
            release.tag_name, CURRENT_VERSION, release.html_url
        );
        return Ok(false);
    }

    println!(
        "[Update] Descargando {} (actual: v{})...",
        release.tag_name, CURRENT_VERSION
    );

    let dl_client = Client::builder()
        .user_agent(format!("RunePolle/{CURRENT_VERSION}"))
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let bytes = dl_client
        .get(&asset.browser_download_url)
        .send()
        .map_err(|e| format!("Error descargando {}: {e}", asset.name))?
        .bytes()
        .map_err(|e| format!("Error leyendo binario: {e}"))?;

    if bytes.len() < 64_000 || &bytes[..2] != b"MZ" {
        return Err("El archivo descargado no es un ejecutable Windows válido".to_string());
    }

    let current_exe =
        std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
    let old_exe = old_exe_path(&current_exe);
    let new_exe = new_exe_path(&current_exe);

    fs::write(&new_exe, &bytes)
        .map_err(|e| format!("No se pudo escribir {}: {e}", new_exe.display()))?;

    if old_exe.exists() {
        let _ = fs::remove_file(&old_exe);
    }
    fs::rename(&current_exe, &old_exe)
        .map_err(|e| format!("No se pudo respaldar ejecutable actual: {e}"))?;

    if let Err(e) = fs::rename(&new_exe, &current_exe) {
        let _ = fs::rename(&old_exe, &current_exe);
        return Err(format!("No se pudo reemplazar ejecutable: {e}"));
    }

    println!("[Update] Actualizado a {}. Reiniciando...", release.tag_name);
    Command::new(&current_exe)
        .spawn()
        .map_err(|e| format!("No se pudo relanzar {}: {e}", current_exe.display()))?;

    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_newer_semver() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("v0.10.0", "0.2.0"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("v0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
    }
}
