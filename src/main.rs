#![cfg_attr(windows, windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

mod buffer;
mod clip;
mod cleanup;
mod config;
mod games;
mod i18n;
mod cover;
mod library;
mod update;
mod log;
mod meta;
mod player;
#[cfg(windows)]
mod win;

fn main() {
    log::init(if std::env::args().any(|a| a == "--biblioteca") { "ventana" } else { "programa" });
    #[cfg(windows)]
    win::run();
    // Fuera de Windows solo existe para probar la interfaz en un navegador.
    #[cfg(not(windows))]
    library::dev_server();
}

/// Ventanas abiertas (para que el usuario elija cuál es un juego).
fn platform_windows() -> Vec<(String, String)> {
    #[cfg(windows)]
    return win::game::open_windows();
    #[cfg(not(windows))]
    vec![("javaw.exe".into(), "Minecraft 1.21".into())]
}

fn platform_reveal(_path: &std::path::Path, _select: bool) {
    #[cfg(windows)]
    win::reveal(_path, _select);
}

fn platform_admin(_set: Option<bool>) -> bool {
    #[cfg(windows)]
    return win::admin(_set);
    #[cfg(not(windows))]
    false
}

fn platform_autostart(_set: Option<&str>) -> String {
    #[cfg(windows)]
    return win::autostart(_set);
    #[cfg(not(windows))]
    "no".into()
}

fn platform_test_sound(_volume: u32) {
    #[cfg(windows)]
    win::test_sound(_volume);
}

fn platform_pick_folder() -> String {
    #[cfg(windows)]
    return win::pick_folder();
    #[cfg(not(windows))]
    String::new()
}

fn platform_mics() -> Vec<(String, String)> {
    #[cfg(windows)]
    return win::audio::mics();
    #[cfg(not(windows))]
    vec![("a".into(), "Micrófono USB (prueba)".into()), ("b".into(), "Auriculares (prueba)".into())]
}

fn platform_copy_file(_path: &std::path::Path) -> anyhow::Result<()> {
    #[cfg(windows)]
    return win::copy_file(_path);
    #[cfg(not(windows))]
    Ok(())
}
