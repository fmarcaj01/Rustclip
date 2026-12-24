//! Registro de errores: `rustclip.log` junto al programa. Pensado para que un usuario con un fallo
//! pueda mandar el archivo (o el informe de Ajustes) y se vea qué pasó.
use crate::config::base_dir;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX: u64 = 1_000_000;

pub fn path() -> PathBuf {
    base_dir().join("rustclip.log")
}

fn stamp() -> String {
    #[cfg(windows)]
    {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
    #[cfg(not(windows))]
    {
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        format!("t+{s}")
    }
}

/// Último mensaje y cuántas veces seguidas se ha repetido (para no llenar el archivo con reintentos).
static LAST: Mutex<(String, u32)> = Mutex::new((String::new(), 0));

fn write(level: &str, msg: &str) {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path()) else { return };
    if last.0 == format!("{level}{msg}") {
        last.1 += 1;
        return;
    }
    if last.1 > 0 {
        let _ = writeln!(f, "{} (el mensaje anterior se repitió {} veces más)", stamp(), last.1);
    }
    *last = (format!("{level}{msg}"), 0);
    let _ = writeln!(f, "{} [{level}] {}", stamp(), msg.trim_end());
}

pub fn info(msg: &str) {
    write("info", msg);
}

pub fn error(msg: &str) {
    write("ERROR", msg);
}

/// Se llama al arrancar cada proceso (`tag` = "programa" o "ventana"): rota el archivo, apunta
/// versión y entorno y captura los fallos graves (panics) con su traza.
pub fn init(tag: &str) {
    if std::fs::metadata(path()).map(|m| m.len() > MAX).unwrap_or(false) {
        let _ = std::fs::rename(path(), base_dir().join("rustclip.old.log"));
    }
    info(&format!("=== RustClip {VERSION} ({tag}) · {} ===", std::env::consts::OS));
    let tag = tag.to_string();
    std::panic::set_hook(Box::new(move |p| {
        let bt = std::backtrace::Backtrace::force_capture();
        error(&format!("FALLO GRAVE en {tag}: {p}\n{bt}"));
    }));
    // Datos del entorno, sin bloquear el arranque.
    std::thread::spawn(|| {
        let ff = crate::clip::ffmpeg().arg("-version").output().ok().and_then(|o| String::from_utf8(o.stdout).ok());
        match ff.as_deref().and_then(|s| s.lines().next()) {
            Some(l) => info(&format!("ffmpeg: {l}")),
            None => error("ffmpeg no se encuentra: ejecuta instalar-ffmpeg.bat o copia ffmpeg.exe junto a rustclip.exe"),
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            if let Ok(o) = std::process::Command::new("cmd").args(["/c", "ver"]).creation_flags(0x0800_0000).output() {
                info(&format!("sistema: {}", String::from_utf8_lossy(&o.stdout).trim()));
            }
        }
    });
}

/// Informe para mandar a quien da soporte: versión, ajustes (sin rutas ni nombres) y el final de los registros.
pub fn report() -> std::io::Result<PathBuf> {
    fn tail(p: PathBuf, n: usize) -> String {
        // El log rotado va delante: justo tras rotar, el actual casi no tiene nada.
        let mut s = std::fs::read_to_string(p.with_extension("old.log")).unwrap_or_default();
        s += &std::fs::read_to_string(&p).unwrap_or_default();
        let lines: Vec<&str> = s.lines().collect();
        lines[lines.len().saturating_sub(n)..].join("\n")
    }
    let c = crate::config::Config::load().unwrap_or_default();
    let ajustes = format!(
        "calidad={} resolucion={} fps={} mbps={} codec={} duracion={}s sesion_auto={} microfono={} ruido={} directo={} ptt={} escritorio={} sistema={}",
        c.calidad, c.resolucion, c.fps, c.mbps, c.codec, c.segundos, c.sesion_auto, c.microfono, c.reducir_ruido, c.micro_directo, c.push_to_talk, c.modo_escritorio, c.grabar_sistema
    );
    let enc = crate::clip::encoders().join(", ");
    let text = format!(
        "INFORME DE RUSTCLIP {VERSION}\nSistema: {}\nCodificadores que funcionan: {enc}\nAjustes: {ajustes}\n\n--- rustclip.log (últimas 150 líneas) ---\n{}\n\n--- ffmpeg.log (captura) ---\n{}\n",
        std::env::consts::OS,
        tail(path(), 150),
        tail(base_dir().join("ffmpeg.log"), 60),
    );
    // Fuera tu carpeta de usuario: el informe se puede compartir sin datos personales.
    let text = match std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        Ok(home) if home.len() > 3 => text.replace(&home, "%USERPROFILE%"),
        _ => text,
    };
    let out = base_dir().join("informe-rustclip.txt");
    std::fs::write(&out, text)?;
    Ok(out)
}
