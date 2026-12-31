//! Sonido del editor. Lo reproduce RustClip y no WebView2: al compartir la ventana (Discord, OBS)
//! Windows solo entrega el audio del programa dueño de la ventana, y el proceso de audio de
//! WebView2 (msedgewebview2.exe) se queda fuera.
use crate::clip::{self, ffmpeg};
use anyhow::Result;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

pub const RATE: u32 = 48_000;
/// Desfase con el vídeo a partir del cual se recoloca el sonido.
const DRIFT: i64 = RATE as i64 / 8;

/// Lo que la ventana dice que debe sonar ahora (`name` vacío = nada).
#[derive(serde::Deserialize, Default, Debug)]
#[serde(default)]
pub struct Update {
    pub name: String,
    pub playing: bool,
    /// Posición del vídeo en segundos.
    pub t: f64,
    /// (pista, volumen): 1.0 = como está grabada.
    pub tracks: Vec<(usize, f32)>,
}

pub struct Mixer {
    /// Carpeta temporal con las pistas descomprimidas.
    dir: PathBuf,
    name: String,
    files: HashMap<usize, File>,
    tracks: Vec<(usize, f32)>,
    /// Siguiente muestra (por canal) que se va a entregar.
    pos: u64,
    pub playing: bool,
}

impl Mixer {
    pub fn new(dir: PathBuf) -> Self {
        let _ = std::fs::remove_dir_all(&dir);
        Self { dir, name: String::new(), files: HashMap::new(), tracks: Vec::new(), pos: 0, playing: false }
    }

    /// `input` es el archivo del clip `u.name`.
    pub fn apply(&mut self, u: Update, input: &Path) -> Result<()> {
        if u.name != self.name {
            self.files.clear();
            let _ = std::fs::remove_dir_all(&self.dir);
            self.name = u.name.clone();
            self.playing = false;
        }
        if !self.name.is_empty() {
            for &(index, _) in &u.tracks {
                if self.files.contains_key(&index) {
                    continue;
                }
                std::fs::create_dir_all(&self.dir)?;
                let out = self.dir.join(format!("{index}.pcm"));
                let mut c = ffmpeg();
                c.arg("-y").arg("-i").arg(input).arg("-map").arg(format!("0:a:{index}"));
                clip::run(c.args(["-f", "s16le", "-ar", "48000", "-ac", "2"]).arg(&out))?;
                self.files.insert(index, File::open(out)?);
            }
        }
        let want = (u.t.max(0.0) * RATE as f64) as u64;
        if !self.playing || (want as i64 - self.pos as i64).abs() > DRIFT {
            self.pos = want;
        }
        self.tracks = u.tracks;
        self.playing = u.playing && !self.name.is_empty();
        Ok(())
    }

    /// Los siguientes `frames` de la mezcla, en PCM de 16 bits estéreo.
    pub fn fill(&mut self, frames: usize) -> Vec<u8> {
        let mut mix = vec![0f32; frames * 2];
        let mut buf = vec![0u8; frames * 4];
        for &(index, volume) in &self.tracks {
            let Some(f) = self.files.get_mut(&index) else { continue };
            if volume <= 0.0 || f.seek(SeekFrom::Start(self.pos * 4)).is_err() {
                continue;
            }
            let mut n = 0;
            while n < buf.len() {
                match f.read(&mut buf[n..]) {
                    Ok(0) | Err(_) => break,
                    Ok(k) => n += k,
                }
            }
            for (out, s) in mix.iter_mut().zip(buf[..n].chunks_exact(2)) {
                *out += i16::from_le_bytes([s[0], s[1]]) as f32 * volume;
            }
        }
        self.pos += frames as u64;
        mix.iter().flat_map(|s| (s.clamp(-32768.0, 32767.0) as i16).to_le_bytes()).collect()
    }
}

/// Hilo que reproduce. Devuelve por dónde mandarle los cambios.
#[cfg(windows)]
pub fn spawn() -> std::sync::mpsc::Sender<Update> {
    let (tx, rx) = std::sync::mpsc::channel::<Update>();
    std::thread::spawn(move || {
        let _ = wasapi::initialize_mta();
        let dir = std::env::temp_dir().join("rustclip-player");
        let mut mixer = Mixer::new(dir);
        let mut out = None;
        loop {
            // Sonando no se espera; parado, el hilo duerme hasta que haya algo que hacer.
            let next = if mixer.playing { rx.try_recv().ok() } else { rx.recv().map(Some).unwrap_or_else(|_| std::process::exit(0)) };
            // Si se han acumulado avisos, solo vale el último.
            if let Some(u) = next.map(|u| rx.try_iter().last().unwrap_or(u)) {
                let result = crate::config::Config::load()
                    .and_then(|c| if u.name.is_empty() { Ok(PathBuf::new()) } else { crate::library::clip_path(&c, &u.name) })
                    .and_then(|input| mixer.apply(u, &input));
                if let Err(e) = result {
                    crate::log::error(&format!("sonido del editor: {e:#}"));
                }
            }
            if !mixer.playing {
                if let Some(o) = out.take() {
                    stop(o);
                }
                continue;
            }
            if let Err(e) = play(&mut out, &mut mixer) {
                // Por ejemplo, se desconectaron los auriculares: se reabre en el siguiente aviso.
                crate::log::error(&format!("sonido del editor: {e}"));
                out = None;
                mixer.playing = false;
            }
        }
    });
    tx
}

#[cfg(windows)]
type Output = (wasapi::AudioClient, wasapi::AudioRenderClient, wasapi::Handle);

#[cfg(windows)]
fn stop(out: Output) {
    let _ = out.0.stop_stream();
}

#[cfg(windows)]
fn play(out: &mut Option<Output>, mixer: &mut Mixer) -> Result<(), Box<dyn std::error::Error>> {
    use wasapi::*;
    let fresh = out.is_none();
    if fresh {
        let device = DeviceEnumerator::new()?.get_default_device(&Direction::Render)?;
        let mut client = device.get_iaudioclient()?;
        let format = WaveFormat::new(16, 16, &SampleType::Int, RATE as usize, 2, None);
        let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 400_000 };
        client.initialize_client(&format, &Direction::Render, &mode)?;
        let event = client.set_get_eventhandle()?;
        let render = client.get_audiorenderclient()?;
        *out = Some((client, render, event));
    }
    let Some((client, render, event)) = out.as_ref() else { return Ok(()) };
    let frames = client.get_available_space_in_frames()? as usize;
    render.write_to_device(frames, &mixer.fill(frames), None)?;
    if fresh {
        client.start_stream()?;
    }
    let _ = event.wait_for_event(100);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mezcla_y_posicion() {
        let root = std::env::temp_dir().join(format!("rustclip-player-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let clip = root.join("a.mp4");
        clip::run(ffmpeg()
            .args(["-y", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=3",
                   "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo", "-t", "3",
                   "-map", "0:a", "-map", "1:a", "-c:a", "aac"])
            .arg(&clip))
        .unwrap();
        let update = |t, playing, v0, v1| Update { name: "a.mp4".into(), playing, t, tracks: vec![(0, v0), (1, v1)] };
        let loud = |b: &[u8]| b.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs()).max().unwrap();
        let mut m = Mixer::new(root.join("pcm"));
        m.apply(update(1.0, true, 1.0, 1.0), &clip).unwrap();
        assert!(loud(&m.fill(4800)) > 1000);
        assert_eq!(m.pos, 48_000 + 4800);
        // Un desfase pequeño no recoloca; uno grande sí.
        m.apply(update(1.05, true, 1.0, 1.0), &clip).unwrap();
        assert_eq!(m.pos, 48_000 + 4800);
        m.apply(update(2.0, true, 0.0, 1.0), &clip).unwrap();
        assert_eq!(m.pos, 96_000);
        // La pista silenciada no suena y pasado el final hay silencio.
        assert_eq!(loud(&m.fill(4800)), 0);
        m.apply(update(10.0, true, 1.0, 1.0), &clip).unwrap();
        assert_eq!(loud(&m.fill(4800)), 0);
        m.apply(Update::default(), Path::new("")).unwrap();
        assert!(!m.playing && !root.join("pcm").exists());
        std::fs::remove_dir_all(root).unwrap();
    }
}
