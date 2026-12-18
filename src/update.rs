//! Buscar y aplicar actualizaciones desde los releases de GitHub.
use crate::config::base_dir;
use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::process::Command;

const REPO: &str = "fmarcaj01/Rustclip";

pub struct Info {
    pub current: String,
    pub latest: String,
    pub newer: bool,
    pub notes: String,
    pub asset: Option<String>,
}

fn nums(v: &str) -> Vec<u32> {
    v.trim().trim_start_matches(['v', 'V']).split('.').map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0)).collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    let (mut a, mut b) = (nums(latest), nums(current));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

fn curl() -> Command {
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

pub fn parse_release(json: &str, current: &str) -> Result<Info> {
    let v: Value = serde_json::from_str(json).context("respuesta no válida de GitHub")?;
    let latest = match v["tag_name"].as_str() {
        Some(t) => t.trim_start_matches(['v', 'V']).to_string(),
        // Aún no hay ningún release publicado.
        None => return Ok(Info { current: current.into(), latest: current.into(), newer: false, notes: String::new(), asset: None }),
    };
    let assets = v["assets"].as_array().cloned().unwrap_or_default();
    let url = |a: &Value| a["browser_download_url"].as_str().map(String::from);
    let asset = assets
        .iter()
        .find(|a| a["name"].as_str().is_some_and(|n| n.ends_with("-portable.zip")))
        .and_then(url);
    Ok(Info {
        current: current.into(),
        newer: is_newer(&latest, current),
        latest,
        notes: v["body"].as_str().unwrap_or("").chars().take(600).collect(),
        asset,
    })
}

pub fn check() -> Result<Info> {
    let o = curl()
        .args(["-sSL", "--connect-timeout", "8", "--max-time", "15", "-H", "User-Agent: RustClip", "-H", "Accept: application/vnd.github+json"])
        .arg(format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .output()
        .context("no se pudo ejecutar curl")?;
    if !o.status.success() {
        bail!("sin conexión con GitHub");
    }
    parse_release(&String::from_utf8_lossy(&o.stdout), crate::log::VERSION)
}

/// Descarga la versión nueva, cierra RustClip y un script la copia encima y lo vuelve a abrir.
#[cfg(windows)]
pub fn apply() -> Result<()> {
    use std::os::windows::process::CommandExt;
    let info = check()?;
    if !info.newer {
        bail!("ya tienes la última versión");
    }
    let url = info.asset.context("la versión nueva no trae el archivo portable")?;
    if !url.to_ascii_lowercase().starts_with(&format!("https://github.com/{}/releases/download/", REPO.to_ascii_lowercase())) {
        bail!("dirección de descarga no válida");
    }
    let dir = base_dir();
    let zip = dir.join("actualizacion.zip");
    let tmp = dir.join("update_tmp");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp)?;
    let ok = curl().args(["-fsSL", "--connect-timeout", "15", "--max-time", "600", "-o"]).arg(&zip).arg(&url).status().is_ok_and(|s| s.success());
    if !ok {
        bail!("no se pudo descargar la actualización");
    }
    let ok = Command::new("tar").arg("-xf").arg(&zip).arg("-C").arg(&tmp).creation_flags(0x0800_0000).status().is_ok_and(|s| s.success());
    let found = std::fs::read_dir(&tmp)?.flatten().any(|e| e.path().join("rustclip.exe").exists()) || tmp.join("rustclip.exe").exists();
    if !ok || !found {
        let _ = std::fs::remove_dir_all(&tmp);
        bail!("el archivo descargado no es válido");
    }
    let script = dir.join("actualizar.ps1");
    std::fs::write(&script, include_str!("actualizar.ps1"))?;
    Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File"])
        .arg(&script)
        .arg("-Dir")
        .arg(&dir)
        .creation_flags(0x0800_0000 | 0x0000_0008)
        .spawn()
        .context("no se pudo lanzar el actualizador")?;
    crate::log::info(&format!("actualizando de {} a {}", info.current, info.latest));
    // El programa en segundo plano guarda lo que esté grabando y se cierra; esta ventana también.
    std::fs::write(base_dir().join("comando.txt"), "quit")?;
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(1200));
        std::process::exit(0);
    });
    Ok(())
}

#[cfg(not(windows))]
pub fn apply() -> Result<()> {
    bail!("la actualización automática solo funciona en Windows")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versiones() {
        assert!(is_newer("1.0.2", "1.0.1") && is_newer("v1.1", "1.0.9") && is_newer("2.0.0", "1.9.9"));
        assert!(!is_newer("1.0.1", "1.0.1") && !is_newer("1.0.0", "1.0.1") && !is_newer("1.0", "1.0.0"));
    }

    #[test]
    fn lee_el_release() {
        let j = r#"{"tag_name":"v1.0.2","body":"Novedades","assets":[{"name":"RustClip-Setup-1.0.2.exe","browser_download_url":"https://x/s.exe"},{"name":"RustClip-1.0.2-portable.zip","browser_download_url":"https://x/p.zip"}]}"#;
        let i = parse_release(j, "1.0.1").unwrap();
        assert!(i.newer && i.latest == "1.0.2" && i.asset.as_deref() == Some("https://x/p.zip"));
        let sin = parse_release(r#"{"message":"Not Found"}"#, "1.0.1").unwrap();
        assert!(!sin.newer);
    }
}
