//! Juegos que RustClip ha visto abiertos (`juegos.json`). Lo escribe el programa al detectarlos
//! y la ventana al borrar uno; los ajustes de cada juego van aparte, en config.toml.
use crate::config::{base_dir, game_key};
use std::collections::BTreeMap;

/// Clave del ejecutable -> nombre propuesto.
pub fn load() -> BTreeMap<String, String> {
    std::fs::read_to_string(base_dir().join("juegos.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn store(list: &BTreeMap<String, String>) {
    let path = base_dir().join("juegos.json");
    let tmp = path.with_extension("json.tmp");
    if serde_json::to_string_pretty(list).is_ok_and(|s| std::fs::write(&tmp, s).is_ok()) {
        let _ = std::fs::rename(tmp, path);
    }
}

pub fn record(exe: &str, name: &str) {
    let (key, mut list) = (game_key(exe), load());
    if list.get(&key).map(String::as_str) != Some(name) {
        list.insert(key, name.into());
        store(&list);
    }
}

pub fn remove(exe: &str) {
    let mut list = load();
    if list.remove(&game_key(exe)).is_some() {
        store(&list);
    }
}

/// Quita lo que Windows no admite en un nombre de archivo (el nombre del juego va en el del clip).
pub fn clean(name: &str) -> String {
    let s: String = name.chars().filter(|c| !c.is_control() && !"<>:\"/\\|?*".contains(*c)).take(60).collect();
    s.trim().trim_end_matches('.').to_string()
}

/// Nombre legible: la carpeta del juego en Steam, Riot, Epic o Xbox; si no, el del ejecutable.
pub fn pretty(path: &str, exe: &str) -> String {
    let lower = exe.to_lowercase();
    if lower.starts_with("fivem") && lower.contains("gtaprocess") {
        return "FiveM".into();
    }
    let parts: Vec<&str> = path.split('\\').collect();
    let folder = parts
        .windows(2)
        .position(|w| ["common", "riot games", "epic games", "xboxgames"].contains(&w[0].to_lowercase().as_str()))
        .map(|i| parts[i + 1])
        .filter(|f| !f.to_lowercase().ends_with(".exe"));
    let stem = exe.strip_suffix(".exe").unwrap_or(exe);
    let mut chars = stem.chars();
    let capital = chars.next().map_or(String::new(), |c| c.to_uppercase().collect::<String>() + chars.as_str());
    clean(folder.unwrap_or(&capital))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombres() {
        assert_eq!(pretty(r"D:\Steam\steamapps\common\Left 4 Dead 2\left4dead2.exe", "left4dead2.exe"), "Left 4 Dead 2");
        assert_eq!(pretty(r"C:\Riot Games\League of Legends\Game\League of Legends.exe", "league of legends.exe"), "League of Legends");
        assert_eq!(pretty(r"C:\x\fivem_b2802_gtaprocess.exe", "fivem_b2802_gtaprocess.exe"), "FiveM");
        assert_eq!(pretty(r"C:\Juegos\javaw.exe", "javaw.exe"), "Javaw");
        assert_eq!(clean(" a:b/c*? "), "abc");
    }
}
