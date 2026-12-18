//! Aviso visual flotante (esquina superior derecha) y sonido propio al guardar un clip.
//! Se ve sobre juegos en ventana y sin bordes; sobre pantalla completa exclusiva no.
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, Once};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_PURGE};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

const W: i32 = 380;
const H: i32 = 64;

static TEXT: Mutex<(String, bool)> = Mutex::new((String::new(), true));
static ALPHA: AtomicU8 = AtomicU8::new(240);
static BUSY: AtomicBool = AtomicBool::new(false);
static CLASS: Once = Once::new();

fn tone(freqs: &[f32]) -> Vec<u8> {
    let rate = 22_050u32;
    let mut pcm: Vec<u8> = Vec::new();
    for f in freqs {
        let n = (rate as f32 * 0.11) as usize;
        for i in 0..n {
            let t = i as f32 / rate as f32;
            let env = (i as f32 / 200.0).min(1.0) * ((n - i) as f32 / 400.0).min(1.0);
            let v = (t * f * std::f32::consts::TAU).sin() * env * 0.35;
            pcm.extend_from_slice(&((v * 32767.0) as i16).to_le_bytes());
        }
    }
    let mut h = Vec::new();
    h.extend_from_slice(b"RIFF");
    h.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    h.extend_from_slice(b"WAVEfmt ");
    for (v, n) in [(16u32, 4), (1, 2), (1, 2), (rate, 4), (rate * 2, 4), (2, 2), (16, 2)] {
        h.extend_from_slice(&v.to_le_bytes()[..n]);
    }
    h.extend_from_slice(b"data");
    h.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    h.extend_from_slice(&pcm);
    h
}

/// Multiplica las muestras de un WAV de 16 bits por `factor` (la curva cuadrática da más control en lo bajo).
fn scale_wav(wav: &[u8], volume: u32) -> Vec<u8> {
    let factor = (volume.min(100) as f32 / 100.0).powi(2);
    let mut out = wav.to_vec();
    if let Some(p) = out.windows(4).position(|w| w == b"data") {
        for s in out[p + 8..].chunks_exact_mut(2) {
            let v = (i16::from_le_bytes([s[0], s[1]]) as f32 * factor) as i16;
            s.copy_from_slice(&v.to_le_bytes());
        }
    }
    out
}

static PLAYING: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn play(wav: Vec<u8>) {
    unsafe {
        // Se corta el sonido anterior antes de soltar su memoria.
        let _ = PlaySoundW(PCWSTR::null(), None, SND_PURGE);
        let mut buf = PLAYING.lock().unwrap();
        *buf = wav;
        let _ = PlaySoundW(PCWSTR(buf.as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC);
    }
}

fn sound(ok: bool, volume: u32) {
    let wav = if ok {
        scale_wav(include_bytes!("../../assets/notify.wav"), volume)
    } else {
        scale_wav(&tone(&[330.0, 220.0]), volume)
    };
    play(wav);
}

/// Para el botón de probar del volumen.
pub fn preview(volume: u32) {
    sound(true, volume);
}

/// Muestra el aviso y/o suena, según los ajustes.
pub fn notify(text: &str, ok: bool, with_sound: bool, with_toast: bool, volume: u32) {
    if with_sound {
        sound(ok, volume);
    }
    if !with_toast || BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    *TEXT.lock().unwrap() = (text.to_string(), ok);
    std::thread::spawn(|| {
        unsafe { run() };
        BUSY.store(false, Ordering::SeqCst);
    });
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                paint(hwnd);
                LRESULT(0)
            }
            WM_TIMER => {
                if wp.0 == 1 {
                    let _ = KillTimer(Some(hwnd), 1);
                    SetTimer(Some(hwnd), 2, 25, None);
                } else {
                    let a = ALPHA.load(Ordering::SeqCst).saturating_sub(18);
                    ALPHA.store(a, Ordering::SeqCst);
                    if a == 0 {
                        let _ = DestroyWindow(hwnd);
                    } else {
                        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), a, LWA_ALPHA);
                    }
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

unsafe fn paint(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut r = RECT::default();
        let _ = GetClientRect(hwnd, &mut r);
        let (text, ok) = TEXT.lock().unwrap().clone();
        let bg = CreateSolidBrush(COLORREF(0x0026_1c18));
        FillRect(dc, &r, bg);
        let _ = DeleteObject(bg.into());
        // Punto de color: verde = bien, rojo = error.
        let dot = CreateSolidBrush(COLORREF(if ok { 0x0078_C850 } else { 0x0052_3BFF }));
        let old_brush = SelectObject(dc, dot.into());
        let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
        let _ = Ellipse(dc, 22, H / 2 - 7, 36, H / 2 + 7);
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        let _ = DeleteObject(dot.into());
        let font = CreateFontW(
            -19, 0, 0, 0, 600, 0, 0, 0,
            FONT_CHARSET(1), FONT_OUTPUT_PRECISION(0), FONT_CLIP_PRECISION(0), FONT_QUALITY(5), 0,
            w!("Segoe UI"),
        );
        let old_font = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00FF_FFFF));
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut tr = RECT { left: 52, top: 0, right: W - 16, bottom: H };
        DrawTextW(dc, &mut wide, &mut tr, DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_END_ELLIPSIS);
        SelectObject(dc, old_font);
        let _ = DeleteObject(font.into());
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe fn run() {
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        CLASS.call_once(|| {
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: module.into(),
                lpszClassName: w!("RustClipToast"),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                ..Default::default()
            };
            RegisterClassW(&class);
        });
        let x = GetSystemMetrics(SM_CXSCREEN) - W - 24;
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            w!("RustClipToast"), w!(""), WS_POPUP, x, 24, W, H, None, None, Some(module.into()), None,
        ) else {
            return;
        };
        ALPHA.store(240, Ordering::SeqCst);
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 240, LWA_ALPHA);
        SetWindowRgn(hwnd, Some(CreateRoundRectRgn(0, 0, W + 1, H + 1, 28, 28)), true);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(Some(hwnd), 1, 2200, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
