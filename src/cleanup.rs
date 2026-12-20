//! Limpieza automática de la carpeta de clips: límite de espacio y antigüedad.
//! Los favoritos no se borran nunca, y tampoco lo que se acaba de guardar.
use crate::config::Config;
use std::collections::BTreeSet;
use std::time::{Duration, SystemTime};

pub struct Clip {
    pub name: String,
    pub size: u64,
    pub modified: SystemTime,
    pub fav: bool,
}

/// Qué clips borrar: primero los demasiado viejos y luego, los más antiguos hasta entrar en el límite.
pub fn plan(clips: &[Clip], now: SystemTime, limit_bytes: u64, days: u32) -> Vec<String> {
    let recent = Duration::from_secs(15 * 60);
    let age = |c: &Clip| now.duration_since(c.modified).unwrap_or_default();
    let mut gone: BTreeSet<String> = BTreeSet::new();
    if days > 0 {
        for c in clips.iter().filter(|c| !c.fav && age(c) > Duration::from_secs(days as u64 * 86_400)) {
            gone.insert(c.name.clone());
        }
    }
    if limit_bytes > 0 {
        let mut total: u64 = clips.iter().filter(|c| !gone.contains(&c.name)).map(|c| c.size).sum();
        let mut old_first: Vec<&Clip> = clips.iter().filter(|c| !c.fav && !gone.contains(&c.name) && age(c) > recent).collect();
        old_first.sort_by_key(|c| c.modified);
        for c in old_first {
            if total <= limit_bytes {
                break;
            }
            total = total.saturating_sub(c.size);
            gone.insert(c.name.clone());
        }
    }
    gone.into_iter().collect()
}

/// Aplica el plan a la carpeta. Devuelve cuántos clips borró.
pub fn run(cfg: &Config) -> usize {
    if cfg.limite_gb == 0 && cfg.borrar_dias == 0 {
        return 0;
    }
    let meta = crate::meta::load(&cfg.carpeta);
    let Ok(dir) = std::fs::read_dir(&cfg.carpeta) else { return 0 };
    let clips: Vec<Clip> = dir
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("mp4")))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let name = e.file_name().to_string_lossy().into_owned();
            Some(Clip { fav: meta.get(&name).is_some_and(|x| x.fav), name, size: m.len(), modified: m.modified().ok()?})
        })
        .collect();
    let doomed = plan(&clips, SystemTime::now(), cfg.limite_gb as u64 * 1_000_000_000, cfg.borrar_dias);
    let mut n = 0;
    for name in &doomed {
        if std::fs::remove_file(cfg.carpeta.join(name)).is_ok() {
            n += 1;
            crate::meta::update(&cfg.carpeta, |m| {
                m.remove(name);
            });
            crate::log::info(&format!("limpieza: borrado {name}"));
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(name: &str, mb: u64, days_old: u64, fav: bool) -> Clip {
        Clip { name: name.into(), size: mb * 1_000_000, modified: SystemTime::now() - Duration::from_secs(days_old * 86_400 + 3600), fav }
    }

    #[test]
    fn limpieza() {
        let now = SystemTime::now();
        let c = vec![clip("a", 500, 10, false), clip("b", 500, 5, false), clip("c", 500, 1, false), clip("f", 900, 40, true)];
        // Solo por días: caen los de más de 7 (el favorito no).
        assert_eq!(plan(&c, now, 0, 7), vec!["a"]);
        // Solo por espacio: 2400 MB, límite 1500 -> se borran los más antiguos que no son favoritos.
        assert_eq!(plan(&c, now, 1_500_000_000, 0), vec!["a", "b"]);
        // El favorito nunca se borra aunque no quepa.
        assert_eq!(plan(&c, now, 100_000_000, 0), vec!["a", "b", "c"]);
        assert!(plan(&c, now, 0, 0).is_empty());
        // Lo recién guardado se respeta.
        let nuevo = vec![Clip { name: "n".into(), size: 5_000_000_000, modified: now, fav: false }];
        assert!(plan(&nuevo, now, 1_000_000_000, 0).is_empty());
    }
}
