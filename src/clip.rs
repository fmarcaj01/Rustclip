//! Lanza FFmpeg: captura de vídeo, guardado de clips y recorte.
use crate::buffer::{assemble, AudioBuf, PcmPart, VideoBuf};
use crate::config::{base_dir, Config};
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn ffmpeg() -> Command {
    let local = base_dir().join("ffmpeg.exe");
    let mut c = Command::new(if local.exists() { local } else { "ffmpeg".into() });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // sin ventana de consola
    }
    c.args(["-hide_banner", "-loglevel", "warning"]);
    c
}

/// Qué se graba: la ventana de un juego o un monitor entero.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source {
    Window(u64),
    Monitor(u32),
}

/// Codificadores de H.264 que se reconocen, del mejor al peor.
pub const CODECS: [&str; 7] = ["h264_nvenc", "h264_amf", "h264_qsv", "libx264", "hevc_nvenc", "hevc_amf", "hevc_qsv"];

/// Los de H.264 (los que usa «Automático»: se ven en cualquier sitio).
pub fn is_h264(c: &str) -> bool {
    !c.starts_with("hevc")
}

/// El mejor H.264 que funciona en este PC.
pub fn best_h264() -> &'static str {
    encoders().iter().copied().find(|c| is_h264(c)).unwrap_or("libx264")
}

/// Cuáles funcionan de verdad en este PC (prueba una codificación mínima con cada uno).
pub fn encoders() -> &'static Vec<&'static str> {
    static FOUND: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    FOUND.get_or_init(|| {
        let tests: Vec<_> = CODECS
            .iter()
            .map(|&c| {
                std::thread::spawn(move || {
                    let ok = ffmpeg()
                        .args(["-nostdin", "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=30", "-frames:v", "5", "-c:v", c, "-f", "null", "-"])
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false);
                    (c, ok)
                })
            })
            .collect();
        let mut v: Vec<&'static str> = tests.into_iter().filter_map(|t| t.join().ok()).filter(|r| r.1).map(|r| r.0).collect();
        if v.is_empty() {
            v.push("libx264");
        }
        if !v.iter().any(|c| is_h264(c)) {
            v.insert(0, "libx264");
        }
        v
    })
}

/// "auto" = el mejor que funcione; si eliges uno concreto se respeta.
pub fn resolve_codec(c: &Config) -> String {
    if c.codec == "auto" || !encoders().contains(&c.codec.as_str()) {
        best_h264().to_string()
    } else {
        c.codec.clone()
    }
}

/// Tamaño de salida: baja a `c.resolucion` (alto) conservando la proporción; nunca amplía.
fn target_size(c: &Config, native: Option<(u32, u32)>) -> Option<(u32, u32)> {
    let (w, h) = native?;
    if h == 0 || h <= c.resolucion {
        return None;
    }
    let tw = ((c.resolucion as f64 * w as f64 / h as f64) / 2.0).round() as u32 * 2;
    Some((tw, c.resolucion))
}

/// Windows Graphics Capture -> codificador de la GPU sin pasar por la CPU. Salida TS por stdout.
/// `native` = tamaño actual de lo que se graba, para poder reducir la resolución.
pub fn capture_args(c: &Config, source: Source, native: Option<(u32, u32)>) -> Vec<String> {
    let codec = resolve_codec(c);
    // HEVC comprime mejor: con el 60 % del bitrate queda igual y los archivos pesan menos.
    let rate = if is_h264(&codec) { format!("{}M", c.mbps) } else { format!("{}k", c.mbps * 600) };
    let (what, extra) = match source {
        // capture_border=0: solo el contenido, sin la barra de título.
        Source::Window(h) => (format!("hwnd={h}"), ":capture_cursor=1:capture_border=0"),
        Source::Monitor(m) => (format!("monitor_idx={m}"), ""),
    };
    // El tamaño queda fijado al empezar; si la ventana cambia se escala con bandas.
    let (w, h) = target_size(c, native).map(|(w, h)| (w.to_string(), h.to_string())).unwrap_or(("-2".into(), "-2".into()));
    let grab = format!("gfxcapture={what}{extra}:max_framerate={}:width={w}:height={h}:resize_mode=scale_aspect", c.fps);
    let fps = c.fps.to_string();
    let gop = (c.fps / 2).max(1).to_string(); // keyframe cada 0,5 s para recortar con precisión
    let mut a: Vec<String> = ["-f", "lavfi", "-i", &grab].map(String::from).to_vec();
    match codec.as_str() {
        "h264_nvenc" => a.extend(["-c:v", "h264_nvenc", "-preset", "p4", "-rc", "cbr", "-forced-idr", "1"].map(String::from)),
        "h264_amf" => a.extend(["-c:v", "h264_amf", "-usage", "lowlatency", "-rc", "cbr", "-quality", "balanced"].map(String::from)),
        "hevc_nvenc" => a.extend(["-c:v", "hevc_nvenc", "-preset", "p4", "-rc", "cbr", "-forced-idr", "1"].map(String::from)),
        "hevc_amf" => a.extend(["-c:v", "hevc_amf", "-usage", "lowlatency", "-rc", "cbr", "-quality", "balanced"].map(String::from)),
        "hevc_qsv" => a.extend(["-vf", "hwmap=derive_device=qsv,format=qsv", "-c:v", "hevc_qsv", "-preset", "veryfast"].map(String::from)),
        "h264_qsv" => a.extend(["-vf", "hwmap=derive_device=qsv,format=qsv", "-c:v", "h264_qsv", "-preset", "veryfast"].map(String::from)),
        _ => a.extend(["-vf", "hwdownload,format=bgra,format=yuv420p", "-c:v", "libx264", "-preset", "veryfast", "-tune", "zerolatency"].map(String::from)),
    }
    a.extend(
        ["-fps_mode", "cfr", "-r", &fps, "-b:v", &rate, "-maxrate", &rate, "-bufsize", &rate,
         "-g", &gop, "-bf", "0", "-f", "mpegts", "-flush_packets", "1", "pipe:1"]
            .map(String::from),
    );
    a
}

/// Ajustes del micrófono que se aplican al guardar un clip.
#[derive(Clone, Copy)]
pub struct MicOptions {
    pub denoise: bool,
    /// 1.0 = sin cambios
    pub gain: f32,
    /// 0-100: más alto = la puerta de ruido se abre con sonidos más bajos
    pub sensitivity: u32,
}

/// Nivel de habla de este micro (tras el volumen y el filtro) -> umbral de la puerta de ruido.
/// Así sirve igual con un micro bajo que con uno alto.
/// Prioridad baja y pocos hilos: guardar un clip no debe quitarle CPU al juego ni a la captura.
pub fn ffmpeg_low() -> Command {
    let mut c = ffmpeg();
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000 | 0x0000_4000); // sin consola + BELOW_NORMAL
    }
    c.args(["-nostdin", "-threads", "2", "-filter_threads", "1"]);
    c
}

/// Pasa el micro (fichero PCM crudo) por volumen + filtro + RNNoise UNA sola vez y calcula el umbral
/// de la puerta de ruido a partir del propio audio ya limpio. El fichero se sustituye por el limpio.
fn denoise_file(dir: &Path, name: &str, mic: &MicOptions) -> Option<f32> {
    use std::io::Read;
    let mut c = ffmpeg_low();
    c.current_dir(dir).args([
        "-y", "-f", "s16le", "-ar", "48000", "-ac", "2", "-i", name, "-af",
        &format!("volume={},highpass=f=100,arnndn=m=rn.rnnn", mic.gain),
        "-c:a", "pcm_s16le", "-f", "s16le", "mic_dn.pcm",
    ]);
    run(&mut c).ok()?;
    std::fs::rename(dir.join("mic_dn.pcm"), dir.join(name)).ok()?;
    // RMS cada 50 ms (2 canales), leyendo el fichero a trozos. Solo cuentan ventanas con sonido.
    let mut f = std::io::BufReader::new(std::fs::File::open(dir.join(name)).ok()?);
    let mut win = vec![0u8; 2400 * 4];
    let mut levels: Vec<f32> = Vec::new();
    while f.read_exact(&mut win).is_ok() {
        let sum: f64 = win.chunks_exact(2).map(|b| { let v = i16::from_le_bytes([b[0], b[1]]) as f64 / 32768.0; v * v }).sum();
        let rms = (sum / (win.len() / 2) as f64).sqrt();
        let db = (20.0 * rms.max(1e-9).log10()) as f32;
        if db > -70.0 {
            levels.push(db);
        }
    }
    if levels.len() < 10 {
        return None;
    }
    levels.sort_by(|a, b| a.total_cmp(b));
    let speech = levels[levels.len() * 9 / 10];
    // Sensibilidad 50 = 8 dB por debajo de la voz; 100 = 14 dB (deja pasar sonidos más bajos).
    let offset = 2.0 + mic.sensitivity.min(100) as f32 * 0.12;
    Some(10f32.powf((speech - offset).clamp(-55.0, -18.0) / 20.0))
}

const MODEL: &[u8] = include_bytes!("../assets/rnnoise.rnnn");

pub enum VideoData {
    Mem(crate::buffer::RamVideo),
    Files(Vec<PathBuf>),
}

pub enum PcmData {
    Mem(Vec<u8>),
    /// Audio de la RAM sin copiar todavía; `write_clip` lo convierte fuera de los bloqueos.
    View(crate::buffer::AudioView),
    Parts(Vec<PcmPart>),
}

pub struct Snapshot {
    video: VideoData,
    tracks: Vec<(&'static str, PcmData)>,
    /// Carpeta con los enlaces temporales a los bloques del buffer; se borra al terminar.
    scratch: PathBuf,
    pub secs: f64,
}

impl Snapshot {
    /// Pasa el audio de la RAM a PCM (la copia pesada) y quita las pistas en silencio.
    fn materialize(&mut self) {
        let tracks = std::mem::take(&mut self.tracks);
        self.tracks = tracks
            .into_iter()
            .filter_map(|(name, t)| match t {
                PcmData::View(v) => {
                    let pcm = v.render();
                    pcm.iter().any(|b| *b != 0).then_some((name, PcmData::Mem(pcm)))
                }
                other => Some((name, other)),
            })
            .collect();
    }
}

/// Copia rápida de los buffers (se hace con los locks cogidos). `take`: la sesión se entrega entera
/// y los buffers quedan vacíos para empezar otra.
pub fn snapshot(
    video: &mut VideoBuf,
    audio: &mut [(&'static str, &mut AudioBuf)],
    offset_ms: i64,
    take: bool,
    scratch: &Path,
) -> Option<Snapshot> {
    let (mut from, mut to, data) = match video {
        VideoBuf::Ram(r, _) => {
            let (f, t, b) = r.snapshot()?;
            (f, t, VideoData::Mem(b))
        }
        VideoBuf::Disk(d) => {
            let (f, t, files) = d.snapshot(&scratch.join("v"), take)?;
            (f, t, VideoData::Files(files))
        }
    };
    let secs = to.saturating_duration_since(from).as_secs_f64();
    let d = std::time::Duration::from_millis(offset_ms.unsigned_abs().min(2000));
    if offset_ms > 0 {
        // offset positivo = el audio suena más tarde
        from = from.checked_sub(d)?;
        to = to.checked_sub(d)?;
    } else {
        from += d;
        to += d;
    }
    let mut tracks = Vec::new();
    for (i, (name, buf)) in audio.iter_mut().enumerate() {
        match buf {
            AudioBuf::Ram(r, _) => {
                // Sin nada grabado (audio desactivado) no se crea una pista muda.
                let view = r.view(from, to);
                if !view.is_empty() {
                    tracks.push((*name, PcmData::View(view)));
                }
            }
            AudioBuf::Disk(dk) => {
                if dk.is_empty() {
                    continue;
                }
                let parts = dk.plan(from, to, &scratch.join(format!("a{i}")), take);
                if parts.iter().any(|p| matches!(p, PcmPart::File { .. })) {
                    tracks.push((*name, PcmData::Parts(parts)));
                }
            }
        }
    }
    Some(Snapshot { video: data, tracks, scratch: scratch.to_path_buf(), secs })
}

/// Junta vídeo + pistas en un MP4. Pista 1 = mezcla (la que suena en Discord), luego separadas.
pub fn write_clip(mut s: Snapshot, out: &Path, mic: &MicOptions) -> Result<()> {
    s.materialize();
    let tmp = out.with_extension("tmp");
    std::fs::create_dir_all(&tmp)?;
    let result = (|| -> Result<()> {
        let video = tmp.join("v.ts");
        let mut cmd = ffmpeg_low();
        let denoise = mic.denoise;
        cmd.arg("-y");
        match &s.video {
            VideoData::Mem(b) => {
                b.write_to(&video)?;
                cmd.arg("-i").arg(&video);
            }
            // Los bloques se leen tal cual (protocolo concat, sin copiarlos). Rutas relativas a
            // `scratch` para no pasar de la longitud máxima de la línea de comandos de Windows.
            VideoData::Files(files) if files.len() <= 1500 => {
                let rel: Vec<String> = files
                    .iter()
                    .filter_map(|f| f.strip_prefix(&s.scratch).ok())
                    .map(|f| f.to_string_lossy().replace('\\', "/"))
                    .collect();
                cmd.current_dir(&s.scratch).arg("-i").arg(format!("concat:{}", rel.join("|")));
            }
            VideoData::Files(files) => {
                let mut w = std::io::BufWriter::new(std::fs::File::create(&video)?);
                for f in files {
                    std::io::copy(&mut std::fs::File::open(f)?, &mut w)?;
                }
                drop(w);
                cmd.arg("-i").arg(&video);
            }
        }
        let mut names = Vec::new();
        for (i, (name, pcm)) in s.tracks.iter().enumerate() {
            let f = format!("a{i}.pcm");
            match pcm {
                PcmData::Mem(b) => std::fs::write(tmp.join(&f), b)?,
                PcmData::View(_) => unreachable!("materialize() ya lo convirtió"),
                PcmData::Parts(p) => assemble(p, &tmp.join(&f))?,
            }
            names.push((*name, f));
        }
        // Puerta de ruido: umbral por micro (None = sin puerta). El audio ya sale limpio de denoise_file.
        let mut gate: Option<f32> = None;
        let mut cleaned = false;
        if denoise {
            // Modelo RNNoise incluido en el programa; ffmpeg lo lee desde esta carpeta temporal.
            std::fs::write(tmp.join("rn.rnnn"), MODEL)?;
            if let Some((_, f)) = names.iter().find(|t| t.0 == "Micro") {
                // Si falla, el micro se queda tal cual (sin limpiar).
                let before = std::fs::metadata(tmp.join(f)).map(|m| m.len()).unwrap_or(0);
                let thr = denoise_file(&tmp, f, mic);
                cleaned = before > 0 && std::fs::metadata(tmp.join(f)).is_ok();
                gate = thr;
            }
        }
        for (_, f) in &names {
            cmd.args(["-f", "s16le", "-ar", "48000", "-ac", "2", "-i"]).arg(tmp.join(f));
        }
        cmd.args(["-map", "0:v"]);
        let n = names.len();
        let mut titles = Vec::new();
        let mut graph = Vec::new();
        let mut mix = Vec::new();
        let mut out_maps = Vec::new();
        for (i, (name, _)) in names.iter().enumerate() {
            if *name == "Micro" && (cleaned || (mic.gain - 1.0).abs() > 0.01) {
                let mut chain = Vec::new();
                if !cleaned && (mic.gain - 1.0).abs() > 0.01 {
                    chain.push(format!("volume={}", mic.gain));
                }
                if let Some(t) = gate {
                    chain.push(format!("agate=threshold={t:.5}:ratio=20:attack=3:release=200:range=0.003:detection=rms"));
                }
                chain.push("alimiter=limit=0.95:level=disabled".into());
                graph.push(format!("[{0}:a]{1},asplit=2[m{0}][o{0}]", i + 1, chain.join(",")));
                mix.push(format!("[m{}]", i + 1));
                out_maps.push(format!("[o{}]", i + 1));
            } else {
                mix.push(format!("[{}:a]", i + 1));
                out_maps.push(format!("{}:a", i + 1));
            }
        }
        if n > 1 {
            graph.push(format!("{}amix=inputs={n}:normalize=0,alimiter=limit=0.95[mix]", mix.concat()));
        }
        if !graph.is_empty() {
            cmd.arg("-filter_complex").arg(graph.join(";"));
        }
        if n > 1 {
            cmd.args(["-map", "[mix]"]);
            titles.push("Mezcla");
        }
        for (i, (name, _)) in names.iter().enumerate() {
            cmd.arg("-map").arg(&out_maps[i]);
            titles.push(name);
        }
        for (i, t) in titles.iter().enumerate() {
            cmd.arg(format!("-metadata:s:a:{i}")).arg(format!("handler_name={t}"));
        }
        cmd.args(["-c:v", "copy", "-c:a", "aac", "-b:a", "160k", "-shortest", "-movflags", "+faststart"]);
        run(cmd.arg(out))
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_dir_all(&s.scratch);
    result
}

impl Snapshot {
    /// Descarta la copia (por ejemplo, una sesión de apenas unos segundos).
    pub fn discard(self) {
        let _ = std::fs::remove_dir_all(&self.scratch);
    }
}

pub fn run(cmd: &mut Command) -> Result<()> {
    let o = cmd.output().context("no se pudo ejecutar ffmpeg")?;
    if !o.status.success() {
        let err = String::from_utf8_lossy(&o.stderr);
        let lines: Vec<&str> = err.lines().collect();
        crate::log::error(&format!("ffmpeg falló ({}):\n{}", o.status, lines[lines.len().saturating_sub(20)..].join("\n")));
        bail!("ffmpeg: {}", err);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    /// Prueba completa sin GPU: fuente sintética + x264 en lugar de ddagrab + NVENC.
    #[test]
    fn graba_recorta_y_mezcla() {
        let mut child = ffmpeg()
            .args(["-re", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=30", "-t", "8",
                   "-c:v", "libx264", "-preset", "ultrafast", "-g", "30", "-bf", "0",
                   "-f", "mpegts", "-flush_packets", "1", "pipe:1"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let root = std::env::temp_dir().join(format!("rustclip-buf-{}", std::process::id()));
        let mut ring = VideoBuf::new(&root, Some(Duration::from_secs(4)));
        let mut a = AudioBuf::new(&root, Some(Duration::from_secs(4)));
        let mut b = AudioBuf::new(&root, Some(Duration::from_secs(4)));
        let mut m = AudioBuf::new(&root, Some(Duration::from_secs(4)));
        let mut out = child.stdout.take().unwrap();
        let mut buf = [0u8; 4096];
        loop {
            let n = out.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            let now = Instant::now();
            ring.push(&buf[..n], now);
            a.push(vec![3; 768], now);
            b.push(vec![5; 768], now);
            m.push(vec![7; 768], now);
        }
        child.wait().unwrap();
        let dir = std::env::temp_dir().join(format!("rustclip-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("c.mp4");
        let snap = snapshot(&mut ring, &mut [("Juego", &mut a), ("Sistema", &mut b), ("Micro", &mut m)], 0, false, &dir.join("sc")).unwrap();
        write_clip(snap, &file, &MicOptions { denoise: true, gain: 2.0, sensitivity: 50 }).unwrap();
        // Solo volumen, sin supresión de ruido.
        let snap2 = snapshot(&mut ring, &mut [("Juego", &mut a), ("Sistema", &mut b), ("Micro", &mut m)], 0, false, &dir.join("sc")).unwrap();
        let only_gain = dir.join("gain.mp4");
        write_clip(snap2, &only_gain, &MicOptions { denoise: false, gain: 3.0, sensitivity: 50 }).unwrap();
        let info2 = String::from_utf8(ffmpeg().args(["-loglevel", "info", "-i"]).arg(&only_gain).output().unwrap().stderr).unwrap();
        assert_eq!(info2.matches("Audio: aac").count(), 4, "{info2}");
        let info = String::from_utf8(ffmpeg().args(["-loglevel", "info", "-i"]).arg(&file).output().unwrap().stderr).unwrap();
        println!("{info}");
        assert_eq!(info.matches("Audio: aac").count(), 4);
        // Editor: recorte + dos pistas remezcladas, una sola pista y sin audio.
        for (name, tracks, expected) in [("a.mp4", vec![(1, 1.5), (2, 0.5)], 3), ("b.mp4", vec![(2, 1.0)], 1), ("mudo.mp4", vec![], 0)] {
            let out = dir.join(name);
            crate::library::export(&file, &out, 1.0, 3.0, &tracks).unwrap();
            let info = String::from_utf8(ffmpeg().args(["-loglevel", "info", "-i"]).arg(&out).output().unwrap().stderr).unwrap();
            assert_eq!(info.matches("Audio: aac").count(), expected, "{info}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Buffer en disco: 80 s sintéticos (más rápido que el tiempo real), ventana de 65 s y sesión completa.
    #[test]
    fn disco_y_sesion() {
        sin_audio();
        let out = ffmpeg()
            .args(["-f", "lavfi", "-i", "testsrc=size=160x120:rate=30", "-t", "80",
                   "-c:v", "libx264", "-preset", "ultrafast", "-g", "15", "-bf", "0",
                   "-f", "mpegts", "-flush_packets", "1", "pipe:1"])
            .output()
            .unwrap()
            .stdout;
        let root = std::env::temp_dir().join(format!("rustclip-disk-{}", std::process::id()));
        let base = Instant::now();
        let total = 80.0;
        let chunks: Vec<&[u8]> = out.chunks(4096).collect();
        for (keep, expect_min, expect_max) in [(Some(Duration::from_secs(65)), 60.0, 77.0), (None, 78.0, 81.0)] {
            let mut v = VideoBuf::new(&root, keep);
            let mut a = AudioBuf::new(&root, keep);
            let mut m = AudioBuf::new(&root, keep);
            let mut last = 0.0;
            for (i, c) in chunks.iter().enumerate() {
                let t = total * (i + 1) as f64 / chunks.len() as f64;
                let now = base + Duration::from_secs_f64(t);
                v.push(c, now);
                let n = (((t - last) * 192_000.0) as usize) & !3;
                a.push(vec![3; n], now);
                m.push(vec![7; n], now);
                last = t;
            }
            let dir = root.join("sc");
            let snap = snapshot(&mut v, &mut [("Juego", &mut a), ("Micro", &mut m)], 0, keep.is_none(), &dir).unwrap();
            assert!(snap.secs > expect_min && snap.secs < expect_max, "duración del buffer {}", snap.secs);
            let file = root.join(format!("out{}.mp4", keep.is_some()));
            write_clip(snap, &file, &MicOptions { denoise: false, gain: 1.0, sensitivity: 50 }).unwrap();
            let (dur, tracks) = crate::library::probe(&file).unwrap();
            assert!(dur > expect_min - 2.0 && dur < expect_max + 1.0, "mp4 de {dur} s");
            assert_eq!(tracks.len(), 3, "mezcla + 2 pistas");
            if keep.is_none() {
                // Tras llevarse la sesión el buffer queda vacío para empezar otra.
                assert!(v.started().is_none());
            }
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    /// Un clip «Sin audio» sale sin ninguna pista (lo llama `disco_y_sesion`).
    fn sin_audio() {
        let out = ffmpeg()
            .args(["-f", "lavfi", "-i", "testsrc=size=160x120:rate=30", "-t", "4",
                   "-c:v", "libx264", "-preset", "ultrafast", "-g", "15", "-bf", "0",
                   "-f", "mpegts", "-flush_packets", "1", "pipe:1"])
            .output()
            .unwrap()
            .stdout;
        let root = std::env::temp_dir().join(format!("rustclip-mudo-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let keep = Some(Duration::from_secs(15));
        let (mut v, mut a) = (VideoBuf::new(&root, keep), AudioBuf::new(&root, keep));
        let base = Instant::now();
        let chunks: Vec<&[u8]> = out.chunks(4096).collect();
        for (i, c) in chunks.iter().enumerate() {
            v.push(c, base + Duration::from_secs_f64(4.0 * (i + 1) as f64 / chunks.len() as f64));
        }
        let snap = snapshot(&mut v, &mut [("Juego", &mut a)], 0, false, &root.join("sc")).unwrap();
        assert!(snap.tracks.is_empty());
        let file = root.join("mudo.mp4");
        write_clip(snap, &file, &MicOptions { denoise: false, gain: 1.0, sensitivity: 50 }).unwrap();
        assert!(crate::library::probe(&file).unwrap().1.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reduce_sin_ampliar() {
        let mut c = Config::default();
        c.calidad = "720p30".into();
        let c = c.sanitize();
        assert_eq!(target_size(&c, Some((2560, 1440))), Some((1280, 720)));
        assert_eq!(target_size(&c, Some((1280, 720))), None);
        assert_eq!(target_size(&c, Some((1024, 600))), None);
        let args = capture_args(&c, Source::Window(5), Some((1920, 1080))).join(" ");
        assert!(args.contains("width=1280:height=720") && args.contains("-r 30") && args.contains("-b:v 6M"), "{args}");
    }
}
