//! Traducciones: el texto base es el español y `lang.tsv` trae es · en · fr · de · ru por línea.
use std::collections::HashMap;
use std::sync::OnceLock;

pub const LANGS: [&str; 5] = ["es", "en", "fr", "de", "ru"];
const TSV: &str = include_str!("lang.tsv");

/// español → [en, fr, de, ru]
pub fn table() -> &'static HashMap<String, Vec<String>> {
    static T: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
    T.get_or_init(|| {
        TSV.lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .filter_map(|l| {
                let mut c = l.split('\t').map(str::to_string);
                let es = c.next()?;
                let rest: Vec<String> = c.collect();
                (rest.len() == 4).then_some((es, rest))
            })
            .collect()
    })
}

fn from_locale(tag: &str) -> &'static str {
    let code = tag.trim().to_ascii_lowercase();
    LANGS.iter().copied().find(|l| code.starts_with(l)).unwrap_or("en")
}

pub fn system() -> &'static str {
    #[cfg(windows)]
    {
        use windows::Win32::Globalization::GetUserDefaultLocaleName;
        let mut buf = [0u16; 85];
        let n = unsafe { GetUserDefaultLocaleName(&mut buf) };
        if n > 0 {
            return from_locale(&String::from_utf16_lossy(&buf[..(n as usize - 1)]));
        }
        "en"
    }
    #[cfg(not(windows))]
    from_locale(&std::env::var("LANG").unwrap_or_default())
}

pub fn resolve(choice: &str) -> String {
    if LANGS.contains(&choice) { choice.to_string() } else { system().to_string() }
}

fn one(lang: &str, es: &str) -> Option<String> {
    let i = LANGS.iter().position(|l| *l == lang)?;
    if i == 0 {
        return Some(es.to_string());
    }
    table().get(es).map(|v| v[i - 1].clone())
}

/// Traduce un texto en español; «Título · detalle» traduce solo el título.
pub fn tr(lang: &str, es: &str) -> String {
    if lang == "es" {
        return es.to_string();
    }
    if let Some(t) = one(lang, es) {
        return t;
    }
    if let Some((head, tail)) = es.split_once(" · ") {
        if let Some(t) = one(lang, head) {
            return format!("{t} · {tail}");
        }
    }
    es.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traduce() {
        assert_eq!(tr("en", "Salir"), "Exit");
        assert_eq!(tr("ru", "Clip guardado · Balatro"), "Клип сохранён · Balatro");
        assert_eq!(tr("es", "Salir"), "Salir");
        assert_eq!(tr("de", "texto sin traducir"), "texto sin traducir");
        assert_eq!(resolve("fr"), "fr");
        assert!(LANGS.contains(&resolve("xx").as_str()));
    }

    #[test]
    fn tabla_completa() {
        let marcas = |s: &str| (0..4).map(|i| s.matches(&format!("{{{i}}}")).count()).collect::<Vec<_>>();
        assert!(table().len() > 200);
        for (es, v) in table() {
            assert_eq!(v.len(), 4);
            for t in v {
                assert!(!t.trim().is_empty(), "{es}");
                assert_eq!(marcas(t), marcas(es), "marcadores en {es}");
            }
        }
    }
}
