//! Parte específica de Windows: hilos de captura, atajos, bandeja.
pub mod audio;
pub mod game;
mod toast;
mod ui;

use crate::buffer::{AudioBuf, VideoBuf};
use crate::clip;
use crate::config::{self, Config};
use std::io::{Read, Write};
use std::process::Stdio;
use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIconBuilder};
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_NOREPEAT};
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Shared {
    pub config: RwLock<Config>,
    /// Sube cada vez que cambia la configuración para reiniciar la captura.
    pub version: AtomicU64,
    pub video: Mutex<VideoBuf>,
    pub game_audio: Mutex<AudioBuf>,
    pub system_audio: Mutex<AudioBuf>,
    pub mic_audio: Mutex<AudioBuf>,
    pub session: Mutex<Session>,
    /// Carpeta de los buffers en disco (se vacía al arrancar).
    pub root: std::path::PathBuf,
    pub game: Mutex<Option<Game>>,
    /// Nombre de lo que hay ahora en el buffer de vídeo.
    pub recorded: Mutex<String>,
    pub recording: AtomicBool,
    pub error: Mutex<String>,
    /// Grabación en pausa (a mano, desde la bandeja o la ventana).
    pub paused: AtomicBool,
}

/// Estado de la grabación por sesiones (duración = «Sesión completa»).
#[derive(Default)]
pub struct Session {
    pub active: bool,
    /// El usuario la paró a mano: no se reanuda sola hasta que se abra otro juego.
    pub manual_stop: bool,
    /// Segundos desde el inicio de la sesión en que se pulsó «clip».
    pub markers: Vec<f64>,
}

#[derive(Clone)]
pub struct Game {
    pub appid: Option<u32>,
    pub hwnd: u64,
    pub pid: u32,
    pub name: String,
    pub exe: String,
}

impl Shared {
    /// Ajustes en vigor: los generales con lo que cambie el juego abierto.
    pub fn effective(&self) -> Config {
        let exe = self.game.lock().unwrap().as_ref().map(|g| g.exe.clone());
        let c = self.config.read().unwrap();
        // En modo escritorio se graba la pantalla, no un juego concreto.
        c.for_game(exe.as_deref().filter(|_| !c.modo_escritorio))
    }
}

pub fn reveal(path: &std::path::Path, select: bool) {
    let mut c = std::process::Command::new("explorer");
    if select {
        c.raw_arg(format!("/select,\"{}\"", path.display()));
    } else {
        c.arg(path);
    }
    let _ = c.spawn();
}

pub fn log(msg: &str) {
    crate::log::info(msg);
}

const LAYERS: &str = r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers";

fn reg(args: &[&str]) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let o = std::process::Command::new("reg").args(args).creation_flags(0x0800_0000).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// ¿Está marcado para abrirse siempre como administrador? (`set` lo cambia.)
pub fn admin(set: Option<bool>) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let exe = exe.to_string_lossy().into_owned();
    match set {
        Some(true) => {
            reg(&["add", LAYERS, "/v", &exe, "/t", "REG_SZ", "/d", "~ RUNASADMIN", "/f"]);
        }
        Some(false) => {
            reg(&["delete", LAYERS, "/v", &exe, "/f"]);
        }
        None => {}
    }
    reg(&["query", LAYERS, "/v", &exe]).is_some_and(|o| o.contains("RUNASADMIN"))
}

const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

fn startup_shortcut() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|a| std::path::PathBuf::from(a).join(r"Microsoft\Windows\Start Menu\Programs\Startup\RustClip.lnk"))
}

/// Iniciar con Windows: "no", "si" (abre la ventana) o "minimizado" (solo la bandeja).
pub fn autostart(set: Option<&str>) -> String {
    let Ok(exe) = std::env::current_exe() else { return "no".into() };
    if let Some(mode) = set {
        // El acceso directo que crea el instalador se sustituye por esta opción.
        if let Some(l) = startup_shortcut() {
            let _ = std::fs::remove_file(l);
        }
        match mode {
            "si" => {
                reg(&["add", RUN, "/v", "RustClip", "/t", "REG_SZ", "/d", &format!("\"{}\"", exe.display()), "/f"]);
            }
            "minimizado" => {
                reg(&["add", RUN, "/v", "RustClip", "/t", "REG_SZ", "/d", &format!("\"{}\" --minimizado", exe.display()), "/f"]);
            }
            _ => {
                reg(&["delete", RUN, "/v", "RustClip", "/f"]);
            }
        }
    }
    match reg(&["query", RUN, "/v", "RustClip"]) {
        Some(o) if o.contains("RustClip") => if o.contains("--minimizado") { "minimizado" } else { "si" }.into(),
        _ if startup_shortcut().is_some_and(|l| l.exists()) => "minimizado".into(),
        _ => "no".into(),
    }
}

pub fn message(text: &str) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), w!("RustClip"), MB_OK | MB_ICONWARNING);
    }
}

pub fn run() {
    if std::env::args().any(|a| a == "--biblioteca") {
        ui::run();
        return;
    }
    if let Err(e) = daemon() {
        crate::log::error(&format!("{e:#}"));
        message(&format!("{e:#}"));
    }
}

fn open_app() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--biblioteca").spawn();
    }
}

/// Registra los atajos (llegan como mensajes a este hilo). Devuelve el error, si lo hay.
fn register_keys(cfg: &Config) -> String {
    let mut error = String::new();
    for (id, key) in [(1, &cfg.tecla_clip), (2, &cfg.tecla_marcar_juego), (3, &cfg.tecla_sesion)] {
        unsafe {
            let _ = UnregisterHotKey(None, id);
            if key.is_empty() {
                continue;
            }
            // Los botones del ratón no se pueden registrar como atajo: los lee key_poll.
            let done = config::parse_key(key).is_ok_and(|(mods, vk)| {
                (4..=6).contains(&vk) || RegisterHotKey(None, id, HOT_KEY_MODIFIERS(mods) | MOD_NOREPEAT, vk).is_ok()
            });
            if !done {
                error = format!("La tecla {key} la usa otro programa; cámbiala en Ajustes");
            }
        }
    }
    error
}

fn daemon() -> anyhow::Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _mutex = CreateMutexW(None, false, w!("RustClip.instancia"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // Segundo doble clic: solo se abre la ventana.
            if !std::env::args().any(|a| a == "--minimizado") {
                ui::run();
            }
            return Ok(());
        }
    }
    let _ = std::fs::remove_file(config::base_dir().join("rustclip.log"));
    let cfg = Config::load().map_err(|e| anyhow::anyhow!("config.toml mal escrito: {e}"))?;
    let filters = clip::ffmpeg()
        .arg("-filters")
        .output()
        .map_err(|_| anyhow::anyhow!(crate::i18n::tr(&cfg.lang(), "No encuentro ffmpeg.exe. Ejecuta instalar-ffmpeg.bat primero.")))?;
    if !String::from_utf8_lossy(&filters.stdout).contains("gfxcapture") {
        anyhow::bail!(crate::i18n::tr(&cfg.lang(), "Tu ffmpeg.exe es antiguo. Bórralo y ejecuta instalar-ffmpeg.bat."));
    }
    std::fs::create_dir_all(&cfg.carpeta)?;
    let root = config::base_dir().join("buffer");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root)?;
    let key_error = register_keys(&cfg);

    let shared = Arc::new(Shared {
        config: RwLock::new(cfg),
        version: AtomicU64::new(0),
        video: Default::default(),
        game_audio: Default::default(),
        system_audio: Default::default(),
        mic_audio: Default::default(),
        session: Default::default(),
        root,
        game: Default::default(),
        recorded: Default::default(),
        recording: AtomicBool::new(false),
        error: Mutex::new(key_error),
        paused: AtomicBool::new(false),
    });
    let s = shared.clone();
    std::thread::spawn(move || video_loop(&s));
    audio::spawn(&shared);
    game::spawn(&shared);

    let menu = Menu::new();
    let lang = shared.config.read().unwrap().lang();
    let app = MenuItem::new(crate::i18n::tr(&lang, "Abrir RustClip"), true, None);
    let save = MenuItem::new(crate::i18n::tr(&lang, "Guardar clip"), true, None);
    let pause = MenuItem::new(crate::i18n::tr(&lang, "Pausar / reanudar grabación"), true, None);
    let sess = MenuItem::new(crate::i18n::tr(&lang, "Parar / iniciar sesión"), true, None);
    let quit = MenuItem::new(crate::i18n::tr(&lang, "Salir"), true, None);
    menu.append_items(&[&app, &save, &sess, &pause, &quit])?;
    {
        let shared = shared.clone();
        std::thread::spawn(move || key_poll(shared));
    }
    let _tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("RustClip")
        .with_icon(icon()?)
        .build()?;
    // Con --minimizado (inicio con Windows) arranca solo en la bandeja, sin abrir la ventana.
    if !std::env::args().any(|a| a == "--minimizado") {
        open_app();
    }

    let mut config_time = modified();
    let mut tick = 0u64;
    unsafe {
        SetTimer(None, 0, 500, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            match msg.message {
                WM_HOTKEY => fire(&shared, msg.wParam.0),
                WM_TIMER => {
                    let t = modified();
                    if t != config_time {
                        config_time = t;
                        if let Ok(c) = Config::load() {
                            let old = shared.config.read().unwrap().clone();
                            if old != c {
                                let _ = std::fs::create_dir_all(&c.carpeta);
                                *shared.error.lock().unwrap() = register_keys(&c);
                                // Solo se reinicia la captura si cambia algo del vídeo.
                                let exe = shared.game.lock().unwrap().as_ref().map(|g| g.exe.clone());
                                let video = |c: &Config| {
                                    let c = c.for_game(exe.as_deref().filter(|_| !c.modo_escritorio));
                                    (c.segundos, c.fps, c.resolucion, c.mbps, c.monitor, c.codec)
                                };
                                if video(&old) != video(&c) {
                                    shared.version.fetch_add(1, Ordering::SeqCst);
                                }
                                *shared.config.write().unwrap() = c;
                                tick = 0; // vuelve a aplicar la limpieza con los ajustes nuevos
                            }
                        }
                    }
                    session_tick(&shared);
                    poll_command(&shared);
                    tick += 1;
                    if tick % 1200 == 1 {
                        let cfg = shared.config.read().unwrap().clone();
                        let n = crate::cleanup::run(&cfg);
                        if n > 0 {
                            tell(&cfg, &format!("Espacio liberado · {n}"), true, false);
                        }
                    }
                    write_status(&shared);
                }
                _ => {}
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            while let Ok(e) = MenuEvent::receiver().try_recv() {
                if e.id == app.id() {
                    open_app();
                } else if e.id == save.id() {
                    save_clip(&shared);
                } else if e.id == sess.id() {
                    toggle_session(&shared);
                } else if e.id == pause.id() {
                    toggle_pause(&shared);
                } else if e.id == quit.id() {
                    PostQuitMessage(0);
                }
            }
        }
    }
    // Si sales con una sesión en marcha, se guarda antes de cerrar.
    if let Some(h) = finalize_session(&shared) {
        let _ = h.join();
    }
    let _ = std::fs::remove_file(config::base_dir().join("estado.json"));
    // Al salir, ffmpeg termina solo porque se cierra su tubería.
    Ok(())
}

fn write_status(shared: &Shared) {
    let recording = shared.recording.load(Ordering::SeqCst).then(|| shared.recorded.lock().unwrap().clone());
    let appid = if recording.is_some() && !shared.config.read().unwrap().modo_escritorio {
        shared.game.lock().unwrap().as_ref().and_then(|g| g.appid)
    } else {
        None
    };
    let (cfg_modo, present) = {
        let c = shared.effective();
        (c.segundos == 0, c.modo_escritorio || shared.game.lock().unwrap().is_some())
    };
    let (active, nmarks) = {
        let s = shared.session.lock().unwrap();
        (s.active, s.markers.len())
    };
    let elapsed = shared.video.lock().unwrap().started().map(|t| t.elapsed().as_secs()).unwrap_or(0);
    let status = serde_json::json!({
        "modo": if cfg_modo { "sesion" } else { "clips" },
        "hay_juego": present,
        "sesion": {"activa": active, "tiempo": elapsed, "marcadores": nmarks},
        "activo": true,
        "pausado": shared.paused.load(Ordering::SeqCst),
        "grabando": recording,
        "appid": appid,
        "error": *shared.error.lock().unwrap(),
    });
    // Solo se escribe si algo cambió (o cada pocos segundos, para que la ventana vea que sigue vivo).
    static LAST: Mutex<(String, Option<Instant>)> = Mutex::new((String::new(), None));
    let text = status.to_string();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.0 != text || last.1.map_or(true, |t| t.elapsed() >= Duration::from_secs(3)) {
        if std::fs::write(config::base_dir().join("estado.json"), &text).is_ok() {
            *last = (text, Some(Instant::now()));
        }
    }
}

fn modified() -> Option<SystemTime> {
    std::fs::metadata(config::path()).and_then(|m| m.modified()).ok()
}

fn icon() -> anyhow::Result<Icon> {
    Ok(Icon::from_rgba(include_bytes!("../../assets/icon32.rgba").to_vec(), 32, 32)?)
}

/// Deja el fichero en el portapapeles (como copiarlo en el Explorador): se pega con Ctrl+V en Discord.
pub fn copy_file(path: &std::path::Path) -> anyhow::Result<()> {
    let quoted = path.display().to_string().replace('\'', "''");
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-STA", "-Command", &format!("Set-Clipboard -LiteralPath '{quoted}'")])
        .creation_flags(0x0800_0000)
        .output()?;
    if !out.status.success() {
        anyhow::bail!("no se pudo copiar al portapapeles");
    }
    Ok(())
}

/// Reproduce el aviso con el volumen indicado (para probarlo desde los ajustes).
pub fn test_sound(volume: u32) {
    toast::preview(volume);
}

/// Selector de carpetas de Windows. Devuelve "" si se cancela.
pub fn pick_folder() -> String {
    let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8;Add-Type -AssemblyName System.Windows.Forms;\
        $o=New-Object System.Windows.Forms.Form -Property @{TopMost=$true};\
        $f=New-Object System.Windows.Forms.FolderBrowserDialog;$f.Description='Carpeta para tus clips';\
        if($f.ShowDialog($o) -eq 'OK'){[Console]::Out.Write($f.SelectedPath)}";
    std::process::Command::new("powershell")
        .args(["-NoProfile", "-STA", "-Command", script])
        .creation_flags(0x0800_0000)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// Lo que hay que grabar ahora: nada, salvo que haya juego o el usuario pida escritorio.
fn wanted(shared: &Shared) -> Option<(clip::Source, String)> {
    if shared.paused.load(Ordering::SeqCst) {
        return None;
    }
    let cfg = shared.effective();
    // En modo sesión solo se graba mientras haya una sesión en marcha.
    if cfg.segundos == 0 && !shared.session.lock().unwrap().active {
        return None;
    }
    if cfg.modo_escritorio {
        return Some((clip::Source::Monitor(cfg.monitor), "Escritorio".into()));
    }
    let game = shared.game.lock().unwrap();
    game.as_ref().map(|g| (clip::Source::Window(g.hwnd), g.name.clone()))
}

fn video_loop(shared: &Shared) {
    // Capturas seguidas que no arrancaron; a la tercera se avisa (una vez por juego).
    let mut fails = 0u32;
    let mut warned: Option<clip::Source> = None;
    loop {
        let Some((source, name)) = wanted(shared) else {
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };
        let version = shared.version.load(Ordering::SeqCst);
        let cfg = shared.effective();
        let log_path = config::base_dir().join("ffmpeg.log");
        let errors = std::fs::File::create(log_path).map(Stdio::from).unwrap_or_else(|_| Stdio::null());
        let native = native_size(source);
        let mut cap = clip::ffmpeg();
        {
            // La captura va con prioridad algo alta para que el juego o un guardado no la dejen sin CPU.
            use std::os::windows::process::CommandExt;
            cap.creation_flags(0x0800_0000 | 0x0000_8000); // sin consola + ABOVE_NORMAL
        }
        unsafe {
            use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL};
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
        }
        let child = cap
            .args(clip::capture_args(&cfg, source, native))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(errors)
            .spawn();
        match child {
            Ok(mut child) => {
                let mut out = child.stdout.take().expect("stdout");
                let mut buf = vec![0u8; 64 * 1024];
                let mut started = false;
                let begun = Instant::now();
                while shared.version.load(Ordering::SeqCst) == version
                    && wanted(shared).is_some_and(|w| w.0 == source)
                {
                    match out.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let mut ring = shared.video.lock().unwrap();
                            // El buffer anterior se conserva hasta que llega vídeo nuevo.
                            if !started {
                                started = true;
                                let keep = (cfg.segundos != 0).then(|| Duration::from_secs(cfg.segundos));
                                *ring = VideoBuf::new(&shared.root, keep);
                                shared.game_audio.lock().unwrap().clone_from_new(&shared.root, keep);
                                shared.system_audio.lock().unwrap().clone_from_new(&shared.root, keep);
                                shared.mic_audio.lock().unwrap().clone_from_new(&shared.root, keep);
                                shared.session.lock().unwrap().markers.clear();
                                *shared.recorded.lock().unwrap() = name.clone();
                                shared.recording.store(true, Ordering::SeqCst);
                                crate::log::info(&format!("grabando {name}"));
                            }
                            ring.push(&buf[..n], Instant::now());
                        }
                    }
                }
                shared.recording.store(false, Ordering::SeqCst);
                let exited = child.try_wait().ok().flatten();
                // Si ffmpeg terminó solo estando grabando, queda escrito el porqué (antes era silencioso).
                if started && exited.is_some() && shared.version.load(Ordering::SeqCst) == version && wanted(shared).is_some_and(|w| w.0 == source) {
                    let detail = std::fs::read_to_string(config::base_dir().join("ffmpeg.log")).unwrap_or_default();
                    let lines: Vec<&str> = detail.lines().collect();
                    crate::log::error(&format!(
                        "la captura de {name} se cortó sola tras {} s ({:?}); se reinicia y el buffer anterior se pierde:\n{}",
                        begun.elapsed().as_secs(),
                        exited.unwrap(),
                        lines[lines.len().saturating_sub(12)..].join("\n")
                    ));
                }
                if started {
                    let why = if shared.version.load(Ordering::SeqCst) != version {
                        "cambiaron los ajustes"
                    } else if exited.is_some() {
                        "ffmpeg se cerró"
                    } else if shared.paused.load(Ordering::SeqCst) {
                        "pausa"
                    } else if wanted(shared).is_some() {
                        "cambió la ventana del juego"
                    } else {
                        "juego cerrado o sesión parada"
                    };
                    crate::log::info(&format!("fin de la captura de {name} tras {} s: {why}", begun.elapsed().as_secs()));
                }
                let _ = child.kill();
                let _ = child.wait();
                // Fin de la captura (juego cerrado, sesión parada...): la sesión se guarda entera.
                if started {
                    let _ = finalize_session(shared);
                }
                if started {
                    fails = 0;
                    warned = None;
                } else if shared.version.load(Ordering::SeqCst) == version && begun.elapsed() < Duration::from_secs(20) && wanted(shared).is_some_and(|w| w.0 == source) {
                    fails += 1;
                    if fails >= 3 && warned != Some(source) {
                        warned = Some(source);
                        tell(&cfg, &format!("No se pudo grabar · {name}"), false, true);
                    }
                }
                if !started {
                    let detail = std::fs::read_to_string(config::base_dir().join("ffmpeg.log")).unwrap_or_default();
                    let lines: Vec<&str> = detail.lines().collect();
                    crate::log::error(&format!("la captura no arrancó ({name}):\n{}", lines[lines.len().saturating_sub(15)..].join("\n")));
                    std::thread::sleep(Duration::from_secs(3));
                }
            }
            Err(e) => crate::log::error(&format!("no se pudo lanzar ffmpeg: {e}")),
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Tamaño actual de lo que se va a grabar (zona de la ventana o monitor principal).
fn native_size(source: clip::Source) -> Option<(u32, u32)> {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    unsafe {
        match source {
            clip::Source::Window(h) => {
                let mut r = RECT::default();
                GetClientRect(HWND(h as usize as *mut _), &mut r).ok()?;
                let (w, h) = ((r.right - r.left) as u32, (r.bottom - r.top) as u32);
                (w > 0 && h > 0).then_some((w, h))
            }
            clip::Source::Monitor(0) => Some((GetSystemMetrics(SM_CXSCREEN) as u32, GetSystemMetrics(SM_CYSCREEN) as u32)),
            clip::Source::Monitor(_) => None,
        }
    }
}

/// Ejecuta la acción de un atajo. Llega por dos caminos (aviso de Windows y lectura directa del
/// teclado); si los dos disparan por la misma pulsación solo cuenta una.
fn fire(shared: &Arc<Shared>, id: usize) {
    static LAST: Mutex<[Option<Instant>; 4]> = Mutex::new([None; 4]);
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if id >= 4 || last[id].is_some_and(|t| t.elapsed() < Duration::from_millis(400)) {
            return;
        }
        last[id] = Some(Instant::now());
    }
    match id {
        1 => save_clip(shared),
        2 => game::mark_foreground(shared),
        3 => cut_session(shared),
        _ => {}
    }
}

/// Segunda vía para los atajos: se mira el teclado directamente. Hay juegos (o sus anticheats) que
/// se ejecutan con más permisos y entonces Windows no avisa de las teclas registradas.
fn key_poll(shared: Arc<Shared>) {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    let down = |vk: u32| unsafe { GetAsyncKeyState(vk as i32) } < 0;
    let mut held = [false; 4];
    loop {
        std::thread::sleep(Duration::from_millis(20));
        // Se analizan dentro del bloqueo: sin copiar las cadenas en cada vuelta.
        let keys = {
            let c = shared.config.read().unwrap();
            [(1, config::parse_key(&c.tecla_clip)), (2, config::parse_key(&c.tecla_marcar_juego)), (3, config::parse_key(&c.tecla_sesion))]
        };
        for (id, key) in keys {
            let Ok((mods, vk)) = key else { continue };
            let pressed = down(vk)
                && (mods & 1 == 0 || down(0x12))
                && (mods & 2 == 0 || down(0x11))
                && (mods & 4 == 0 || down(0x10))
                && (mods & 8 == 0 || down(0x5B) || down(0x5C));
            if pressed && !held[id] {
                fire(&shared, id);
            }
            held[id] = pressed;
        }
    }
}

static SEQ: AtomicU64 = AtomicU64::new(0);
/// Un guardado cada vez: si pulsas F8 varias veces no se amontonan procesos compitiendo con el juego.
static SAVING: Mutex<()> = Mutex::new(());

fn mic_options(cfg: &Config) -> clip::MicOptions {
    clip::MicOptions { denoise: cfg.reducir_ruido, gain: cfg.micro_volumen as f32 / 100.0, sensitivity: cfg.micro_sensibilidad }
}

fn tell(cfg: &Config, text: &str, ok: bool, sound: bool) {
    toast::notify(&crate::i18n::tr(&cfg.lang(), text), ok, cfg.sonido && sound, cfg.notificaciones, cfg.volumen_aviso);
}

fn clock(secs: f64) -> String {
    let s = secs as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

fn file_name(cfg: &Config, name: &str) -> std::path::PathBuf {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    cfg.carpeta.join(format!(
        "{name}_{:04}-{:02}-{:02}_{:02}-{:02}-{:02}.mp4",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    ))
}

fn save_clip(shared: &Arc<Shared>) {
    let cfg = shared.config.read().unwrap().clone();
    // Durante una sesión «clip» solo deja un marcador en la barra de reproducción.
    {
        let video = shared.video.lock().unwrap();
        if video.is_session() {
            let t = video.started().map(|s| s.elapsed().as_secs_f64());
            drop(video);
            match t {
                Some(t) if shared.recording.load(Ordering::SeqCst) => {
                    shared.session.lock().unwrap().markers.push(t);
                    tell(&cfg, &format!("Marcador añadido · {}", clock(t)), true, true);
                }
                _ => tell(&cfg, "No hay ninguna sesión grabándose", false, true),
            }
            return;
        }
    }
    let mic = mic_options(&cfg);
    let scratch = shared.root.join(format!("clip{}", SEQ.fetch_add(1, Ordering::SeqCst)));
    let snap = {
        let mut video = shared.video.lock().unwrap();
        let mut game = shared.game_audio.lock().unwrap();
        let mut system = shared.system_audio.lock().unwrap();
        let mut micro = shared.mic_audio.lock().unwrap();
        clip::snapshot(
            &mut video,
            &mut [("Juego", &mut *game), ("Sistema", &mut *system), ("Micro", &mut *micro)],
            cfg.audio_offset_ms,
            false,
            &scratch,
        )
    };
    let Some(snap) = snap else {
        crate::log::error("pulsaste clip pero todavía no hay vídeo en el buffer (mira ffmpeg.log)");
        tell(&cfg, "No hay nada que guardar: abre un juego primero", false, true);
        return;
    };
    let name = shared.recorded.lock().unwrap().clone();
    let out = file_name(&cfg, &name);
    std::thread::spawn(move || {
        let _g = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        let t0 = Instant::now();
        match clip::write_clip(snap, &out, &mic) {
            Ok(()) => {
                log(&format!("clip guardado en {:.1}s: {}", t0.elapsed().as_secs_f32(), out.display()));
                tell(&cfg, &format!("Clip guardado · {name}"), true, true)
            }
            Err(e) => {
                crate::log::error(&format!("al guardar el clip: {e:#}"));
                tell(&cfg, "No se pudo guardar el clip", false, true);
            }
        }
    });
}

/// Guarda la sesión entera (vídeo + pistas + marcadores) y vacía el buffer. La captura sigue.
fn finalize_session(shared: &Shared) -> Option<std::thread::JoinHandle<()>> {
    let cfg = shared.config.read().unwrap().clone();
    let mic = mic_options(&cfg);
    let scratch = shared.root.join(format!("fin{}", SEQ.fetch_add(1, Ordering::SeqCst)));
    let snap = {
        let mut video = shared.video.lock().unwrap();
        if !video.is_session() {
            return None;
        }
        let mut game = shared.game_audio.lock().unwrap();
        let mut system = shared.system_audio.lock().unwrap();
        let mut micro = shared.mic_audio.lock().unwrap();
        clip::snapshot(
            &mut video,
            &mut [("Juego", &mut *game), ("Sistema", &mut *system), ("Micro", &mut *micro)],
            cfg.audio_offset_ms,
            true,
            &scratch,
        )
    };
    let markers = std::mem::take(&mut shared.session.lock().unwrap().markers);
    let snap = snap?;
    if snap.secs < 3.0 {
        snap.discard();
        return None;
    }
    let name = shared.recorded.lock().unwrap().clone();
    let out = file_name(&cfg, &name);
    let secs = snap.secs;
    Some(std::thread::spawn(move || {
        tell(&cfg, "Guardando la sesión…", true, false);
        let _g = SAVING.lock().unwrap_or_else(|e| e.into_inner());
        let t0 = Instant::now();
        match clip::write_clip(snap, &out, &mic) {
            Ok(()) => {
                if let Some(f) = out.file_name().map(|f| f.to_string_lossy().into_owned()) {
                    crate::meta::update(&cfg.carpeta, |m| {
                        let e = m.entry(f).or_default();
                        e.sesion = true;
                        e.marcadores = markers;
                    });
                }
                log(&format!("sesión de {} guardada en {:.0}s: {}", clock(secs), t0.elapsed().as_secs_f32(), out.display()));
                tell(&cfg, &format!("Sesión guardada · {name} ({})", clock(secs)), true, true);
            }
            Err(e) => {
                crate::log::error(&format!("al guardar la sesión: {e:#}"));
                tell(&cfg, "No se pudo guardar la sesión", false, true);
            }
        }
    }))
}

/// Tecla de cortar: guarda lo grabado hasta ahora como un clip largo y empieza otra sesión.
fn cut_session(shared: &Arc<Shared>) {
    let cfg = shared.config.read().unwrap().clone();
    let ok = shared.video.lock().unwrap().is_session() && shared.recording.load(Ordering::SeqCst);
    if !ok {
        tell(&cfg, "No hay ninguna sesión grabándose", false, true);
        return;
    }
    let _ = finalize_session(shared);
}

fn toggle_pause(shared: &Shared) {
    let now = !shared.paused.fetch_xor(true, Ordering::SeqCst);
    let cfg = shared.config.read().unwrap().clone();
    tell(&cfg, if now { "Grabación en pausa" } else { "Grabación reanudada" }, !now, true);
}

fn toggle_session(shared: &Shared) {
    let active = shared.session.lock().unwrap().active;
    if active {
        stop_session(shared);
    } else {
        start_session(shared);
    }
}

fn start_session(shared: &Shared) {
    let cfg = shared.effective();
    if cfg.segundos != 0 {
        tell(&cfg, "Pon la duración en «Sesión completa» (Ajustes) para grabar sesiones", false, true);
        return;
    }
    if !cfg.modo_escritorio && shared.game.lock().unwrap().is_none() {
        tell(&cfg, "No hay ningún juego abierto", false, true);
        return;
    }
    let mut s = shared.session.lock().unwrap();
    s.active = true;
    s.manual_stop = false;
    drop(s);
    tell(&cfg, "Sesión iniciada", true, true);
}

fn stop_session(shared: &Shared) {
    let mut s = shared.session.lock().unwrap();
    s.active = false;
    s.manual_stop = true;
    // La captura se para sola y la sesión se guarda entera.
}

/// Empieza y termina las sesiones solas: al abrir el juego y al cerrarlo.
fn session_tick(shared: &Shared) {
    let (session_mode, auto, desktop) = {
        let c = shared.effective();
        (c.segundos == 0, c.sesion_auto, c.modo_escritorio)
    };
    let present = desktop || shared.game.lock().unwrap().is_some();
    let mut s = shared.session.lock().unwrap();
    if !session_mode {
        s.active = false;
        s.manual_stop = false;
    } else if present {
        if !s.active && auto && !s.manual_stop {
            s.active = true;
        }
    } else {
        s.active = false;
        s.manual_stop = false;
    }
}

/// Órdenes de la ventana (otro proceso) llegan en comando.txt.
fn poll_command(shared: &Arc<Shared>) {
    let path = config::base_dir().join("comando.txt");
    let Ok(cmd) = std::fs::read_to_string(&path) else { return };
    let _ = std::fs::remove_file(&path);
    match cmd.trim() {
        "toggle" => toggle_session(shared),
        "start" => start_session(shared),
        "stop" => stop_session(shared),
        "cut" => cut_session(shared),
        // Salir (lo usa el actualizador): la sesión en curso se guarda al cerrar.
        "pause" => toggle_pause(shared),
        "quit" => unsafe { PostQuitMessage(0) },
        _ => {}
    }
}
