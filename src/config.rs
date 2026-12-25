use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    /// Segundos que guarda el buffer de «clip». 0 = grabar sesiones completas del juego.
    pub segundos: u64,
    /// Sesiones: empezar a grabar solo al abrirse el juego.
    pub sesion_auto: bool,
    /// Al pulsar un marcador de una sesión se seleccionan estos segundos anteriores.
    pub marcador_segundos: u64,
    /// Guarda la sesión entera y empieza otra sin cerrar el juego.
    pub tecla_sesion: String,
    /// "480p15", "720p30", "1080p60" o "personalizada" (usa `resolucion` y `fps`).
    pub calidad: String,
    /// Alto del vídeo: 480, 720 o 1080 (solo cuenta con calidad personalizada; si no, lo fija el preset).
    pub resolucion: u32,
    /// 15, 30 o 60.
    pub fps: u32,
    /// Se calcula solo a partir de resolución y fps.
    pub mbps: u32,
    pub monitor: u32,
    pub codec: String,
    pub microfono: bool,
    pub reducir_ruido: bool,
    /// Volumen del micro en % (100 = sin cambios) y sensibilidad de la supresión (0-100).
    pub micro_volumen: u32,
    pub micro_sensibilidad: u32,
    /// Pide a Windows el micro sin sus efectos (reducción de ruido, etc.).
    pub micro_directo: bool,
    pub volumen_aviso: u32,
    /// Id del dispositivo de micrófono; vacío = el predeterminado de Windows.
    pub microfono_id: String,
    /// "ligera" (720p, sube rápido) u "original"
    pub compartir_calidad: String,
    pub push_to_talk: bool,
    pub tecla_ptt: String,
    /// "" = el del sistema; si no, es / en / fr / de / ru.
    pub idioma: String,
    /// Segundo botón de push to talk (opcional).
    pub tecla_ptt2: String,
    pub sonido: bool,
    pub notificaciones: bool,
    /// "temporal" (72 h) o "permanente"
    pub compartir: String,
    pub audio_offset_ms: i64,
    pub tecla_clip: String,
    pub tecla_marcar_juego: String,
    /// Grabar el monitor entero. Solo si el usuario lo activa.
    pub modo_escritorio: bool,
    pub grabar_sistema: bool,
    /// Audio del propio juego (solo se apaga desde los ajustes de un juego).
    pub grabar_juego: bool,
    /// Ejecutables que el usuario ha marcado como juegos.
    pub juegos: Vec<String>,
    pub carpeta: PathBuf,
    pub ignorar: Vec<String>,
    /// Máximo de GB de la carpeta de clips (0 = sin límite). Los favoritos no se borran nunca.
    pub limite_gb: u32,
    /// Borrar los clips que no son favoritos con más de estos días (0 = nunca).
    pub borrar_dias: u32,
    /// Ajustes propios de cada juego. Va al final: en TOML las tablas tienen que ir detrás.
    pub perfiles: Vec<Perfil>,
}

/// Ajustes personalizados de un juego. Solo cuentan con el interruptor encendido.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Perfil {
    /// Ejecutable normalizado con `game_key`.
    pub exe: String,
    /// Nombre puesto por el usuario ("" = el detectado).
    pub nombre: String,
    pub personalizado: Option<bool>,
    /// "sesion", "clips" o "nada".
    pub modo: String,
    /// Duración del clip.
    pub segundos: u64,
    pub resolucion: u32,
    pub fps: u32,
    /// "juego" (solo el juego), "todo" o "nada".
    pub audio: String,
    pub microfono: Option<bool>,
    /// Formato de la 1.0.11; se convierte a resolución y fps.
    pub calidad: String,
}

impl Perfil {
    pub fn on(&self) -> bool {
        self.personalizado == Some(true)
    }
}

/// Nombre estable de un ejecutable: sin mayúsculas ni números de compilación
/// (FiveM_b2802_GTAProcess.exe cambia de nombre con cada versión del juego).
pub fn game_key(exe: &str) -> String {
    exe.to_lowercase()
        .split('_')
        .filter(|p| !(p.len() > 1 && p.starts_with('b') && p[1..].chars().all(|c| c.is_ascii_digit())))
        .collect::<Vec<_>>()
        .join("_")
}

impl Default for Config {
    fn default() -> Self {
        let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
        Self {
            segundos: 60,
            sesion_auto: true,
            marcador_segundos: 300,
            tecla_sesion: "F10".into(),
            calidad: "1080p60".into(),
            resolucion: 1080,
            fps: 60,
            mbps: 20,
            monitor: 0,
            codec: "auto".into(),
            microfono: true,
            reducir_ruido: false,
            micro_volumen: 100,
            micro_sensibilidad: 50,
            micro_directo: true,
            volumen_aviso: 50,
            microfono_id: String::new(),
            compartir_calidad: "ligera".into(),
            push_to_talk: false,
            tecla_ptt: "V".into(),
            idioma: String::new(),
            tecla_ptt2: String::new(),
            sonido: true,
            notificaciones: true,
            compartir: "temporal".into(),
            audio_offset_ms: 0,
            tecla_clip: "F8".into(),
            tecla_marcar_juego: "F9".into(),
            modo_escritorio: false,
            grabar_sistema: true,
            grabar_juego: true,
            juegos: Vec::new(),
            carpeta: home.join("Videos").join("RustClip"),
            limite_gb: 0,
            borrar_dias: 0,
            perfiles: Vec::new(),
            ignorar: [
                "explorer.exe", "brave.exe", "chrome.exe", "msedge.exe", "firefox.exe", "opera.exe",
                "vlc.exe", "mpc-hc64.exe", "discord.exe", "spotify.exe", "obs64.exe", "code.exe",
                "idea64.exe", "windowsterminal.exe", "searchhost.exe", "startmenuexperiencehost.exe",
                "shellexperiencehost.exe", "applicationframehost.exe", "rustclip.exe",
            ]
            .map(String::from)
            .to_vec(),
        }
    }
}

/// Carpeta donde está el ejecutable (todo es portable).
pub fn base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| ".".into())
}

pub fn path() -> PathBuf {
    base_dir().join("config.toml")
}

/// Duraciones que ofrece la interfaz (0 = sesión completa, solo para el buffer).
pub const DURACIONES: [u64; 7] = [15, 30, 60, 300, 600, 1200, 1800];

/// Ajusta un valor al más cercano de la lista (tope 30 min). `cero`: 0 se respeta.
fn snap(v: u64, list: &[u64], cero: bool) -> u64 {
    if cero && v == 0 {
        return 0;
    }
    *list.iter().min_by_key(|x| x.abs_diff(v)).unwrap()
}

/// Mbps según resolución y fps: menos píxeles o menos fotogramas = archivos más pequeños.
pub fn bitrate(res: u32, fps: u32) -> u32 {
    let base: f64 = match res { 480 => 3.0, 720 => 6.0, _ => 12.0 };
    let f: f64 = match fps { 15 => 0.6, 60 => 1.7, _ => 1.0 };
    ((base * f).round() as u32).max(2)
}

impl Config {
    /// Idioma en uso: el elegido o, si no, el del sistema (inglés si no se reconoce).
    pub fn lang(&self) -> String {
        crate::i18n::resolve(&self.idioma)
    }

    pub fn sanitize(mut self) -> Self {
        self.limite_gb = [0, 20, 50, 100, 250, 500, 1000].into_iter().min_by_key(|x: &u32| x.abs_diff(self.limite_gb)).unwrap();
        self.borrar_dias = [0, 7, 14, 30, 60, 90].into_iter().min_by_key(|x: &u32| x.abs_diff(self.borrar_dias)).unwrap();
        if !crate::i18n::LANGS.contains(&self.idioma.as_str()) {
            self.idioma.clear();
        }
        self.segundos = snap(self.segundos, &DURACIONES, true);
        self.marcador_segundos = snap(self.marcador_segundos, &DURACIONES, false);
        let (res, fps) = match self.calidad.as_str() {
            "480p15" => (480, 15),
            "720p30" => (720, 30),
            "1080p60" => (1080, 60),
            _ => {
                self.calidad = "personalizada".into();
                (snap(self.resolucion as u64, &[480, 720, 1080], false) as u32, snap(self.fps as u64, &[15, 30, 60], false) as u32)
            }
        };
        self.resolucion = res;
        self.fps = fps;
        self.mbps = bitrate(res, fps);
        if self.codec != "auto" && !crate::clip::CODECS.contains(&self.codec.as_str()) {
            self.codec = "auto".into();
        }
        let (segundos, res, fps, sistema, micro) = (self.segundos, self.resolucion, self.fps, self.grabar_sistema, self.microfono);
        let mut seen = std::collections::HashSet::new();
        self.perfiles.retain_mut(|p| {
            p.exe = game_key(&p.exe);
            p.nombre = crate::games::clean(&p.nombre);
            if p.personalizado.is_none() {
                p.personalizado = Some(!p.modo.is_empty() || !p.calidad.is_empty());
                if let Some((r, f)) = p.calidad.split_once('p') {
                    (p.resolucion, p.fps) = (r.parse().unwrap_or(0), f.parse().unwrap_or(0));
                }
            }
            p.calidad.clear();
            // Al encender el interruptor, lo que falte empieza igual que los ajustes generales.
            if p.on() {
                if !["sesion", "clips", "nada"].contains(&p.modo.as_str()) {
                    p.modo = if segundos == 0 { "sesion" } else { "clips" }.into();
                }
                if p.segundos == 0 {
                    p.segundos = if segundos == 0 { 60 } else { segundos };
                }
                p.segundos = snap(p.segundos, &DURACIONES, false).max(15);
                p.resolucion = snap(if p.resolucion == 0 { res } else { p.resolucion } as u64, &[480, 720, 1080], false) as u32;
                p.fps = snap(if p.fps == 0 { fps } else { p.fps } as u64, &[15, 30, 60], false) as u32;
                if !["juego", "todo", "nada"].contains(&p.audio.as_str()) {
                    p.audio = if sistema { "todo" } else { "juego" }.into();
                }
                p.microfono.get_or_insert(micro);
            }
            !p.exe.is_empty() && seen.insert(p.exe.clone())
        });
        self.micro_volumen = self.micro_volumen.min(500);
        self.micro_sensibilidad = self.micro_sensibilidad.min(100);
        self.volumen_aviso = self.volumen_aviso.min(100);
        self
    }

    pub fn profile(&self, exe: &str) -> Option<&Perfil> {
        let key = game_key(exe);
        self.perfiles.iter().find(|p| p.exe == key)
    }

    /// El usuario pidió no grabar nada de este juego.
    pub fn excluded(&self, exe: &str) -> bool {
        self.profile(exe).is_some_and(|p| p.on() && p.modo == "nada")
    }

    /// Nombre que el usuario le ha puesto al juego.
    pub fn custom_name(&self, exe: &str) -> Option<&str> {
        self.profile(exe).map(|p| p.nombre.as_str()).filter(|n| !n.is_empty())
    }

    /// Los ajustes que valen mientras el juego abierto es `exe`.
    pub fn for_game(&self, exe: Option<&str>) -> Self {
        let mut c = self.clone();
        let Some(p) = exe.and_then(|e| self.profile(e)).filter(|p| p.on()) else { return c };
        if p.modo == "sesion" {
            c.segundos = 0;
            c.sesion_auto = true;
        } else {
            c.segundos = p.segundos;
        }
        c.calidad = "personalizada".into();
        c.resolucion = p.resolucion;
        c.fps = p.fps;
        c.grabar_juego = p.audio != "nada";
        c.grabar_sistema = p.audio == "todo";
        c.microfono = p.audio != "nada" && p.microfono.unwrap_or(c.microfono);
        c.sanitize()
    }

    /// Lee config.toml; si no existe lo crea. Si está mal escrito devuelve error sin pisarlo.
    pub fn load() -> anyhow::Result<Self> {
        match std::fs::read_to_string(path()) {
            Ok(s) => Ok(toml::from_str::<Config>(&s)?.sanitize()),
            Err(_) => {
                let c = Config::default();
                c.save()?;
                Ok(c)
            }
        }
    }

    pub fn save(&self) -> anyhow::Result<()> {
        let tmp = path().with_extension("tmp");
        std::fs::write(&tmp, toml::to_string_pretty(self)?)?;
        std::fs::rename(tmp, path())?;
        Ok(())
    }
}

/// "Ctrl+Shift+F8" -> (modificadores de RegisterHotKey, código virtual).
pub fn parse_key(text: &str) -> Result<(u32, u32), String> {
    parse_key_inner(text, false)
}

/// Igual, pero admite una tecla suelta (para push to talk).
pub fn parse_key_any(text: &str) -> Result<(u32, u32), String> {
    parse_key_inner(text, true)
}

fn parse_key_inner(text: &str, bare: bool) -> Result<(u32, u32), String> {
    let mut mods = 0;
    let mut key = None;
    for part in text.split('+').map(|p| p.trim().to_ascii_uppercase()) {
        match part.as_str() {
            "ALT" => mods |= 1,
            "CTRL" => mods |= 2,
            "SHIFT" => mods |= 4,
            "WIN" => mods |= 8,
            k => key = Some(k.to_string()),
        }
    }
    let k = key.ok_or("falta la tecla")?;
    let number = |prefix: &str| k.strip_prefix(prefix).and_then(|n| n.parse::<u32>().ok());
    let single = k.len() == 1 && k.chars().all(|c| c.is_ascii_alphanumeric());
    let vk = if single {
        k.as_bytes()[0] as u32
    } else if let Some(n) = number("F").filter(|n| (1..=24).contains(n)) {
        0x70 + n - 1
    } else if let Some(n) = number("NUM").filter(|n| *n <= 9) {
        0x60 + n
    } else {
        match k.as_str() {
            "PAGEUP" => 0x21,
            "PAGEDOWN" => 0x22,
            "END" => 0x23,
            "HOME" => 0x24,
            "INSERT" => 0x2D,
            "DELETE" => 0x2E,
            "PAUSE" => 0x13,
            "SCROLLLOCK" => 0x91,
            "PRINTSCREEN" => 0x2C,
            "CAPSLOCK" => 0x14,
            "NUMLOCK" => 0x90,
            "TAB" => 0x09,
            "BACKSPACE" => 0x08,
            "SPACE" => 0x20,
            "ENTER" => 0x0D,
            "UP" => 0x26,
            "DOWN" => 0x28,
            "LEFT" => 0x25,
            "RIGHT" => 0x27,
            // Teclado numérico
            "NUMPLUS" => 0x6B,
            "NUMMINUS" => 0x6D,
            "NUMMUL" => 0x6A,
            "NUMDIV" => 0x6F,
            "NUMDOT" => 0x6E,
            // Ratón: botón central y laterales (atrás / adelante). Solo se leen con el teclado en vivo.
            "MOUSE3" => 0x04,
            "MOUSE4" => 0x05,
            "MOUSE5" => 0x06,
            _ => return Err(format!("tecla no admitida: {k}")),
        }
    };
    if !bare && single && mods & (1 | 2 | 8) == 0 {
        return Err("las letras y números necesitan Ctrl, Alt o Win".into());
    }
    Ok((mods, vk))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn teclas() {
        assert_eq!(parse_key("F8"), Ok((0, 0x77)));
        assert_eq!(parse_key("Ctrl+Shift+K"), Ok((6, 'K' as u32)));
        assert!(parse_key("K").is_err());
        assert_eq!(parse_key("F12"), Ok((0, 0x7B)));
        assert_eq!(parse_key("NumPlus"), Ok((0, 0x6B)));
        assert_eq!(parse_key("Ctrl+Num5"), Ok((2, 0x65)));
        assert_eq!(parse_key_any("Mouse4"), Ok((0, 5)));
        assert_eq!(parse_key("Mouse5"), Ok((0, 6)));
        for k in ["Home", "End", "Insert", "Delete", "PageUp", "PageDown", "Up", "NumMinus", "NumMul", "NumDiv", "NumDot", "PrintScreen"] {
            assert!(parse_key(k).is_ok(), "{k}");
        }
    }

    #[test]
    fn perfiles_por_juego() {
        let on = |exe: &str, modo: &str, audio: &str| Perfil { exe: exe.into(), modo: modo.into(), audio: audio.into(), personalizado: Some(true), ..Default::default() };
        let mut c = Config { sesion_auto: false, grabar_sistema: true, ..Config::default() };
        c.perfiles = vec![
            Perfil { resolucion: 720, fps: 30, ..on("FiveM_b2802_GTAProcess.exe", "sesion", "juego") },
            Perfil { segundos: 30, ..on("League of Legends.exe", "clips", "nada") },
            on("balatro.exe", "nada", ""),
            Perfil { exe: "rdr2.exe".into(), nombre: "RDR: 2".into(), personalizado: Some(false), modo: "nada".into(), ..Default::default() },
        ];
        let c = c.sanitize();
        let f = c.for_game(Some("fivem_b3095_gtaprocess.exe"));
        assert_eq!((f.segundos, f.sesion_auto, f.fps, f.mbps, f.grabar_juego, f.grabar_sistema), (0, true, 30, 6, true, false));
        let l = c.for_game(Some("league of legends.exe"));
        assert_eq!((l.segundos, l.grabar_juego, l.grabar_sistema, l.microfono), (30, false, false, false));
        // Con el interruptor apagado manda la configuración general.
        assert!(c.excluded("Balatro.exe") && !c.excluded("rdr2.exe"));
        assert_eq!(c.for_game(Some("rdr2.exe")), c);
        assert_eq!(c.custom_name("RDR2.exe"), Some("RDR 2"));
        // Los ajustes de la 1.0.11 se conservan.
        let old: Config = toml::from_str("[[perfiles]]\nexe='a.exe'\nmodo='sesion'\ncalidad='480p15'").unwrap();
        let a = old.sanitize().for_game(Some("a.exe"));
        assert_eq!((a.segundos, a.resolucion, a.fps), (0, 480, 15));
        // Y se puede guardar y volver a leer.
        assert_eq!(toml::from_str::<Config>(&toml::to_string_pretty(&c).unwrap()).unwrap(), c);
    }

    #[test]
    fn calidad_y_bitrate() {
        let mut c = Config::default();
        c.calidad = "480p15".into();
        let c = c.sanitize();
        assert_eq!((c.resolucion, c.fps, c.mbps), (480, 15, 2));
        let mut c = Config::default();
        c.calidad = "personalizada".into();
        c.resolucion = 700;
        c.fps = 25;
        let c = c.sanitize();
        assert_eq!((c.resolucion, c.fps, c.mbps), (720, 30, 6));
        assert_eq!(Config::default().sanitize().mbps, 20);
        assert!(bitrate(480, 30) < bitrate(720, 30) && bitrate(720, 30) < bitrate(1080, 30));
        assert!(bitrate(1080, 15) < bitrate(1080, 30) && bitrate(1080, 30) < bitrate(1080, 60));
    }
}
