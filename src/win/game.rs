//! Detección de juegos por ventana. No lee la memoria del juego ni inyecta nada.
use super::{Game, Shared};
use crate::config::Config;
use std::sync::Arc;
use std::time::Duration;
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Nunca son juegos, aunque estén en carpetas de Steam/Riot o a pantalla completa.
const NEVER: &[&str] = &[
    "explorer.exe", "steam.exe", "steamwebhelper.exe", "riotclientux.exe", "riotclientservices.exe",
    "leagueclient.exe", "leagueclientux.exe", "epicgameslauncher.exe", "wallpaper32.exe",
    "wallpaper64.exe", "rustclip.exe", "searchhost.exe", "applicationframehost.exe",
    "textinputhost.exe", "lockapp.exe", "microsoft.media.player.exe", "discord.exe", "discordptb.exe", "discordcanary.exe", "shellexperiencehost.exe", "startmenuexperiencehost.exe",
];

struct Window {
    hwnd: HWND,
    pid: u32,
    path: String,
    exe: String,
    /// Ruta con sus mayúsculas, para sacar un nombre bonito.
    real_path: String,
}

fn info(hwnd: HWND) -> Option<Window> {
    unsafe {
        if hwnd.0.is_null() || !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        ok.ok()?;
        let real_path = String::from_utf16_lossy(&buf[..len as usize]);
        let path = real_path.to_lowercase();
        let exe = path.rsplit('\\').next()?.to_string();
        Some(Window { hwnd, pid, path, exe, real_path })
    }
}

/// Descarta ventanas diminutas (avisos, splash, herramientas).
fn big_enough(hwnd: HWND) -> bool {
    let mut r = RECT::default();
    unsafe {
        IsIconic(hwnd).as_bool()
            || (GetClientRect(hwnd, &mut r).is_ok() && r.right >= 480 && r.bottom >= 360)
    }
}

fn fullscreen(hwnd: HWND) -> bool {
    unsafe {
        let mut r = RECT::default();
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetWindowRect(hwnd, &mut r).is_err()
            || !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m).as_bool()
        {
            return false;
        }
        let s = m.rcMonitor;
        r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom
    }
}

/// Pruebas firmes de que es un juego: lo marcó el usuario o está en una carpeta de juegos.
fn strong(w: &Window, cfg: &Config) -> bool {
    // Con ajustes propios cuenta como juego (o, si pidió no grabarlo, como si no existiera).
    if let Some(p) = cfg.profile(&w.exe).filter(|p| p.on()) {
        return p.modo != "nada";
    }
    if cfg.juegos.iter().any(|g| g.eq_ignore_ascii_case(&w.exe)) {
        return true;
    }
    if cfg.ignorar.iter().any(|g| g.eq_ignore_ascii_case(&w.exe)) {
        return false;
    }
    let library = ["\\steamapps\\common\\", "\\riot games\\", "\\epic games\\", "\\xboxgames\\"]
        .iter()
        .any(|d| w.path.contains(d))
        && !w.path.contains("\\launcher\\")
        && !w.path.contains("riot client");
    library || w.exe.contains("gtaprocess")
}

/// En «Programas ignorados» y sin que el usuario lo haya añadido como juego.
fn ignored(exe: &str, cfg: &Config) -> bool {
    let has = |list: &[String]| list.iter().any(|g| g.eq_ignore_ascii_case(exe));
    has(&cfg.ignorar) && !has(&cfg.juegos)
}

fn is_game(w: &Window, cfg: &Config, foreground: bool) -> bool {
    if NEVER.contains(&w.exe.as_str()) || cfg.excluded(&w.exe) || !big_enough(w.hwnd) {
        return false;
    }
    if strong(w, cfg) {
        return true;
    }
    !cfg.ignorar.iter().any(|g| g.eq_ignore_ascii_case(&w.exe)) && foreground && fullscreen(w.hwnd)
}

fn all_windows() -> Vec<Window> {
    unsafe extern "system" fn add(hwnd: HWND, list: LPARAM) -> BOOL {
        let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
        list.push(hwnd);
        true.into()
    }
    let mut handles: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut handles as *mut _ as isize));
    }
    handles
        .into_iter()
        .filter(|h| unsafe { GetWindow(*h, GW_OWNER).map_or(true, |o| o.0.is_null()) })
        .filter_map(info)
        .collect()
}

/// Lista (exe, título) para el desplegable de "Mis juegos".
pub fn open_windows() -> Vec<(String, String)> {
    all_windows()
        .into_iter()
        .filter(|w| !NEVER.contains(&w.exe.as_str()) && big_enough(w.hwnd))
        .filter_map(|w| {
            let mut buf = [0u16; 256];
            let n = unsafe { GetWindowTextW(w.hwnd, &mut buf) };
            (n > 0).then(|| (w.exe, String::from_utf16_lossy(&buf[..n as usize])))
        })
        .collect()
}

/// Nombre detectado (el que se propone en «Ajustes personalizados»).
fn detected_name(w: &Window) -> String {
    let exe = w.real_path.rsplit('\\').next().unwrap_or(&w.exe);
    crate::games::pretty(&w.real_path, exe)
}

fn to_game(w: &Window, previous: Option<&Game>, cfg: &Config) -> Game {
    // El appid de Steam solo se busca cuando cambia el juego.
    let appid = match previous {
        Some(g) if g.pid == w.pid => g.appid,
        _ => crate::cover::steam_appid(&w.path),
    };
    Game {
        exe: w.exe.clone(),
        appid,
        hwnd: w.hwnd.0 as usize as u64,
        pid: w.pid,
        name: cfg.custom_name(&w.exe).map(String::from).unwrap_or_else(|| detected_name(w)),
    }
}

/// F9: la ventana activa es un juego, y se recuerda para la próxima vez.
pub fn mark_foreground(shared: &Shared) {
    let Some(w) = info(unsafe { GetForegroundWindow() }) else { return };
    if NEVER.contains(&w.exe.as_str()) || shared.config.read().unwrap().excluded(&w.exe) {
        return;
    }
    if let Ok(mut c) = Config::load() {
        if !c.juegos.contains(&w.exe) {
            c.juegos.push(w.exe.clone());
            let _ = c.save();
        }
        *shared.config.write().unwrap() = c;
    }
    crate::games::record(&w.exe, &detected_name(&w));
    let previous = shared.game.lock().unwrap().clone();
    let cfg = shared.config.read().unwrap().clone();
    *shared.game.lock().unwrap() = Some(to_game(&w, previous.as_ref(), &cfg));
}

fn set_game(shared: &Shared, game: Option<Game>, window: Option<&Window>) {
    let mut slot = shared.game.lock().unwrap();
    if slot.as_ref().map(|g| g.hwnd) != game.as_ref().map(|g| g.hwnd) {
        match (&game, window) {
            (Some(g), Some(w)) => {
                crate::log::info(&format!("juego detectado: {} (ventana {:#x})", w.exe, g.hwnd));
                crate::games::record(&w.exe, &detected_name(w));
            }
            _ => crate::log::info("ya no hay ningún juego abierto"),
        }
    }
    *slot = game;
}

fn detect(shared: &Shared) {
    let cfg = shared.config.read().unwrap().clone();
    let current = shared.game.lock().unwrap().clone();
    // La ventana del juego actual, si sigue existiendo (Alt-Tab, minimizado).
    let alive = current
        .as_ref()
        .and_then(|g| info(HWND(g.hwnd as usize as *mut _)).filter(|w| w.pid == g.pid && !cfg.excluded(&w.exe) && !ignored(&w.exe, &cfg)));
    let in_session = shared.session.lock().unwrap().active;
    // El juego que está delante manda, pero algo que solo está a pantalla completa (un chat,
    // un navegador) no le quita el sitio a un juego seguro ni corta una sesión en marcha.
    if let Some(w) = info(unsafe { GetForegroundWindow() }) {
        let keep = alive.as_ref().is_some_and(|a| a.hwnd != w.hwnd && (in_session || strong(a, &cfg)));
        if is_game(&w, &cfg, true) && (!keep || strong(&w, &cfg)) {
            set_game(shared, Some(to_game(&w, current.as_ref(), &cfg)), Some(&w));
            return;
        }
    }
    if alive.is_some() {
        return;
    }
    let found = all_windows().into_iter().find(|w| is_game(w, &cfg, false));
    set_game(shared, found.as_ref().map(|w| to_game(w, current.as_ref(), &cfg)), found.as_ref());
}

pub fn spawn(shared: &Arc<Shared>) {
    let shared = shared.clone();
    std::thread::spawn(move || loop {
        detect(&shared);
        std::thread::sleep(Duration::from_secs(1));
    });
}
