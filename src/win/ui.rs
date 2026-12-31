//! Ventana de la aplicación (WebView2). Va en su propio proceso: al cerrarla no consume nada.
use crate::config;
use crate::library;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Fullscreen, WindowBuilder};
use windows::core::{w, PCWSTR};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE};
use wry::{WebContext, WebViewBuilder};

pub fn run() {
    // Si ya hay una abierta, solo se trae al frente.
    unsafe {
        if let Ok(h) = FindWindowW(PCWSTR::null(), w!("RustClip - Mis clips")) {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
            return;
        }
    }
    if let Err(e) = open() {
        super::log(&format!("interfaz: {e:#}"));
        super::message(&format!("No se pudo abrir la ventana (¿falta WebView2 Runtime?): {e}"));
    }
}

fn open() -> anyhow::Result<()> {
    // La página pide la pantalla completa y dice qué debe sonar (JSON).
    let event_loop = EventLoopBuilder::<bool>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("RustClip - Mis clips")
        .with_inner_size(LogicalSize::new(1100.0, 720.0))
        .with_window_icon(tao::window::Icon::from_rgba(include_bytes!("../../assets/icon64.rgba").to_vec(), 64, 64).ok())
        .build(&event_loop)?;
    let url = library::start_local_server(47831).ok_or_else(|| anyhow::anyhow!("no se pudo abrir el puerto local"))?;
    let base = url.clone();
    // Puerto fijo: así el tema y el color elegidos se recuerdan entre sesiones.
    let mut context = WebContext::new(Some(config::base_dir().join("webview")));
    let sound = crate::player::spawn();
    let _webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_navigation_handler(move |u| u.starts_with(&base))
        .with_url(&url)
        .with_ipc_handler(move |msg| {
            if msg.body().starts_with('{') {
                if let Ok(update) = serde_json::from_str(msg.body()) {
                    let _ = sound.send(update);
                }
            } else {
                let _ = proxy.send_event(msg.body() == "fullscreen");
            }
        })
        .build(&window)?;
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(full) => window.set_fullscreen(full.then_some(Fullscreen::Borderless(None))),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            _ => {}
        }
    })
}
