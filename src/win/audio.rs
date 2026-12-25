//! WASAPI: audio del juego, del resto del sistema y micrófono en buffers separados.
use super::{log, Shared};
use crate::buffer::AudioBuf;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wasapi::*;

type Res<T> = Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Game,
    System,
    Mic,
}

/// Qué capturar ahora mismo: (pid, incluir árbol). None = nada.
/// Si no se está grabando vídeo, tampoco se graba audio.
fn target(shared: &Shared, src: Source) -> Option<(u32, bool)> {
    let cfg = shared.effective();
    // En modo sesión no hay audio sin sesión en marcha.
    if cfg.segundos == 0 && !shared.session.lock().unwrap().active {
        return None;
    }
    let game = if cfg.modo_escritorio { None } else { shared.game.lock().unwrap().as_ref().map(|g| g.pid) };
    if game.is_none() && !cfg.modo_escritorio {
        return None;
    }
    match src {
        Source::Game => game.filter(|_| cfg.grabar_juego).map(|p| (p, true)),
        // Todo menos el juego (o menos RustClip en modo escritorio).
        Source::System => cfg.grabar_sistema.then(|| (game.unwrap_or_else(std::process::id), false)),
        Source::Mic => cfg.microfono.then_some((0, false)),
    }
}

fn ring(shared: &Shared, src: Source) -> &Mutex<AudioBuf> {
    match src {
        Source::Game => &shared.game_audio,
        Source::System => &shared.system_audio,
        Source::Mic => &shared.mic_audio,
    }
}

/// Push to talk: el micro solo suena mientras se mantiene la tecla.
fn talking(shared: &Shared) -> bool {
    let cfg = shared.config.read().unwrap();
    if !cfg.push_to_talk {
        return true;
    }
    // Sin ninguna tecla asignada, el micro no se silencia; con una o dos, suena si se mantiene cualquiera.
    let keys: Vec<_> = [&cfg.tecla_ptt, &cfg.tecla_ptt2].into_iter().filter(|k| !k.is_empty()).collect();
    keys.is_empty()
        || keys.iter().any(|k| {
            crate::config::parse_key_any(k)
                .is_ok_and(|(_, vk)| unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk as i32) } < 0)
        })
}

fn capture(shared: &Shared, src: Source, t: (u32, bool)) -> Res<()> {
    let format = WaveFormat::new(16, 16, &SampleType::Int, 48_000, 2, None);
    let (mic_id, mic_raw) = {
        let c = shared.config.read().unwrap();
        (c.microfono_id.clone(), c.micro_directo)
    };
    let mut client = if src == Source::Mic {
        let devices = DeviceEnumerator::new()?;
        let device = if mic_id.is_empty() {
            devices.get_default_device(&Direction::Capture)?
        } else {
            // Si el micro elegido ya no está conectado, se usa el predeterminado.
            devices.get_device(&mic_id).or_else(|_| devices.get_default_device(&Direction::Capture))?
        };
        device.get_iaudioclient()?
    } else {
        AudioClient::new_application_loopback_client(t.0, t.1)?
    };
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };
    // Modo directo: sin los efectos de Windows (reducción de ruido, "claridad de voz"...).
    // Si el controlador no lo admite, se usa el modo normal.
    let mut started = false;
    if src == Source::Mic && mic_raw {
        let _ = client.set_properties(AudioClientProperties::new().set_option(StreamOption::Raw));
        started = client.initialize_client(&format, &Direction::Capture, &mode).is_ok();
        if !started {
            log("micro: el modo directo no es compatible; se usa el modo normal");
            client = {
                let devices = DeviceEnumerator::new()?;
                let device = if mic_id.is_empty() {
                    devices.get_default_device(&Direction::Capture)?
                } else {
                    devices.get_device(&mic_id).or_else(|_| devices.get_default_device(&Direction::Capture))?
                };
                device.get_iaudioclient()?
            };
        }
    }
    if !started {
        client.initialize_client(&format, &Direction::Capture, &mode)?;
    }
    let event = client.set_get_eventhandle()?;
    let reader = client.get_audiocaptureclient()?;
    client.start_stream()?;
    let mut queue: VecDeque<u8> = VecDeque::new();
    while target(shared, src) == Some(t)
        && (src != Source::Mic || {
            let c = shared.config.read().unwrap();
            c.microfono_id == mic_id && c.micro_directo == mic_raw
        })
    {
        // En silencio el loopback no genera eventos: el timeout es normal.
        let _ = event.wait_for_event(100);
        while reader.get_next_packet_size()?.unwrap_or(0) > 0 {
            reader.read_from_device_to_deque(&mut queue)?;
        }
        if src == Source::Mic && !talking(shared) {
            queue.clear();
        }
        if !queue.is_empty() {
            let data: Vec<u8> = queue.drain(..).collect();
            ring(shared, src).lock().unwrap().push(data, Instant::now());
        }
    }
    client.stop_stream()?;
    Ok(())
}

pub fn spawn(shared: &Arc<Shared>) {
    for src in [Source::Game, Source::System, Source::Mic] {
        let shared = shared.clone();
        std::thread::spawn(move || {
            let _ = initialize_mta();
            loop {
                match target(&shared, src) {
                    Some(t) => {
                        if let Err(e) = capture(&shared, src, t) {
                            log(&format!("audio: {e}"));
                            std::thread::sleep(Duration::from_secs(3));
                        }
                    }
                    None => std::thread::sleep(Duration::from_millis(500)),
                }
            }
        });
    }
}

/// Micrófonos conectados: (id, nombre).
pub fn mics() -> Vec<(String, String)> {
    let _ = initialize_mta();
    let Ok(devices) = DeviceEnumerator::new() else { return Vec::new() };
    let Ok(list) = devices.get_device_collection(&Direction::Capture) else { return Vec::new() };
    let count = list.get_nbr_devices().unwrap_or(0);
    (0..count)
        .filter_map(|i| {
            let d = list.get_device_at_index(i).ok()?;
            Some((d.get_id().ok()?, d.get_friendlyname().ok()?))
        })
        .collect()
}
