//! Datos extra de cada clip (favorito, es sesión, marcadores) en `meta.json` dentro de la carpeta de clips.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Entry {
    pub fav: bool,
    pub sesion: bool,
    /// Segundos desde el inicio de la grabación en los que pulsaste «clip».
    pub marcadores: Vec<f64>,
}

pub type Meta = BTreeMap<String, Entry>;

const FILE: &str = "meta.json";

pub fn load(dir: &Path) -> Meta {
    std::fs::read_to_string(dir.join(FILE)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// Lee, modifica y guarda (escritura atómica). Las entradas vacías se eliminan.
pub fn update(dir: &Path, f: impl FnOnce(&mut Meta)) {
    let mut m = load(dir);
    f(&mut m);
    m.retain(|_, e| *e != Entry::default());
    let tmp = dir.join("meta.json.tmp");
    if let Ok(s) = serde_json::to_string(&m) {
        if std::fs::write(&tmp, s).is_ok() {
            let _ = std::fs::rename(tmp, dir.join(FILE));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guarda_y_limpia() {
        let d = std::env::temp_dir().join(format!("rc_meta_{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        update(&d, |m| m.entry("a.mp4".into()).or_default().fav = true);
        update(&d, |m| m.entry("b.mp4".into()).or_default().marcadores = vec![3.5]);
        assert!(load(&d)["a.mp4"].fav);
        update(&d, |m| m.get_mut("a.mp4").unwrap().fav = false);
        assert!(!load(&d).contains_key("a.mp4"));
        assert_eq!(load(&d)["b.mp4"].marcadores, vec![3.5]);
        let _ = std::fs::remove_dir_all(d);
    }
}
