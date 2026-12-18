//! Carátulas de los juegos para la cabecera. El appid sale de los ficheros de instalación de Steam
//! (sin internet); la imagen se descarga una sola vez de Steam y se guarda en `portadas/`.
use std::path::{Path, PathBuf};
use std::process::Command;

fn curl() -> Command {
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.args(["--silent", "--show-error", "--fail", "--location", "--connect-timeout", "10", "--max-time", "25"]);
    c
}

fn quoted_value(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.to_lowercase().strip_prefix(&format!("\"{key}\"")).map(str::to_owned) {
            let start = line.len() - rest.len();
            return line[start..].split('"').nth(1).map(str::to_string);
        }
    }
    None
}

/// Si el juego está en una biblioteca de Steam, devuelve su appid leyendo `appmanifest_*.acf`.
pub fn steam_appid(exe_path: &str) -> Option<u32> {
    let p = exe_path.replace('\\', "/");
    let marker = "/steamapps/common/";
    let i = p.to_lowercase().find(marker)?;
    let folder = p[i + marker.len()..].split('/').next()?.to_lowercase();
    for e in std::fs::read_dir(format!("{}/steamapps", &p[..i])).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
        if quoted_value(&text, "installdir").is_some_and(|d| d.to_lowercase() == folder) {
            return quoted_value(&text, "appid")?.parse().ok();
        }
    }
    None
}

fn plain(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

/// Juegos que no se instalan por Steam pero sí existen allí con otro nombre.
fn alias(name: &str) -> &str {
    let n = plain(name);
    match n.as_str() {
        "rdr2" => "Red Dead Redemption 2",
        "gta5" | "gtav" | "playgtav" => "Grand Theft Auto V",
        "cs2" | "csgo" => "Counter-Strike 2",
        _ if n.starts_with("fivem") => "Grand Theft Auto V",
        _ => name,
    }
}

fn search_appid(name: &str) -> Option<u32> {
    let wanted = plain(alias(name));
    let term: String = alias(name)
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect();
    let out = curl()
        .arg(format!("https://store.steampowered.com/api/storesearch/?term={term}&l=spanish&cc=ES"))
        .output()
        .ok()?;
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    // Solo coincidencia exacta de nombre: mejor sin carátula que una equivocada.
    json["items"].as_array()?.iter()
        .find(|i| i["name"].as_str().is_some_and(|n| plain(n) == wanted))?["id"].as_u64().map(|v| v as u32)
}

fn download(url: &str, to: &Path) -> bool {
    let tmp = to.with_extension("part");
    let ok = curl().arg("-o").arg(&tmp).arg(url).status().is_ok_and(|s| s.success());
    let jpeg = std::fs::read(&tmp).is_ok_and(|b| b.len() > 5_000 && b.starts_with(&[0xFF, 0xD8, 0xFF]));
    if ok && jpeg && std::fs::rename(&tmp, to).is_ok() {
        return true;
    }
    let _ = std::fs::remove_file(&tmp);
    false
}

/// `key` es "app<id>" (Steam) o el nombre del juego. Devuelve la imagen guardada, si hay.
pub fn cover_file(base: &Path, key: &str) -> Option<PathBuf> {
    let dir = base.join("portadas");
    std::fs::create_dir_all(&dir).ok()?;
    let name = plain(key);
    if name.is_empty() {
        return None;
    }
    let file = dir.join(format!("{name}.jpg"));
    if file.exists() {
        return Some(file);
    }
    // Si no se encontró, no se vuelve a buscar hasta pasada una semana.
    let none = dir.join(format!("{name}.none"));
    let week = std::time::Duration::from_secs(7 * 24 * 3600);
    if std::fs::metadata(&none).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < week)) {
        return None;
    }
    let id = key.strip_prefix("app").and_then(|n| n.parse::<u32>().ok()).or_else(|| search_appid(key));
    if let Some(id) = id {
        for kind in ["library_hero.jpg", "header.jpg"] {
            if download(&format!("https://cdn.akamai.steamstatic.com/steam/apps/{id}/{kind}"), &file) {
                return Some(file);
            }
        }
    }
    let _ = std::fs::write(none, "");
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appid_desde_el_manifiesto() {
        let d = std::env::temp_dir().join(format!("rc-steam-{}", std::process::id()));
        let apps = d.join("steamapps");
        std::fs::create_dir_all(apps.join("common/Balatro")).unwrap();
        std::fs::write(apps.join("appmanifest_1.acf"), "\"AppState\"\n{\n\t\"appid\"\t\t\"1\"\n\t\"installdir\"\t\t\"Otro\"\n}").unwrap();
        std::fs::write(apps.join("appmanifest_2379780.acf"), "\"AppState\"\n{\n\t\"appid\"\t\t\"2379780\"\n\t\"installdir\"\t\t\"Balatro\"\n}").unwrap();
        let exe = format!("{}/steamapps/common/balatro/Balatro.exe", d.display());
        assert_eq!(steam_appid(&exe), Some(2379780));
        assert_eq!(steam_appid("C:\\Juegos\\algo.exe"), None);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn portada_en_cache_sin_red() {
        let d = std::env::temp_dir().join(format!("rc-cover-{}", std::process::id()));
        std::fs::create_dir_all(d.join("portadas")).unwrap();
        std::fs::write(d.join("portadas/balatro.jpg"), [0xFF, 0xD8, 0xFF, 0]).unwrap();
        assert!(cover_file(&d, "Balatro").is_some());
        assert_eq!(plain(alias("Rdr2")), plain("Red Dead Redemption 2"));
        std::fs::remove_dir_all(d).unwrap();
    }
}
