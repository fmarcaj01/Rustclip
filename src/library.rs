//! Lógica de la aplicación (biblioteca, editor, ajustes) servida a la interfaz web.
use crate::clip::{self, ffmpeg};
use crate::config::{self, Config};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::path::{Path, PathBuf};

const HTML: &str = include_str!("ui.html");

pub struct Response {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

fn reply(status: u16, kind: &str, body: Vec<u8>) -> Response {
    Response { status, headers: vec![("Content-Type", kind.into())], body }
}

fn ok(v: Value) -> Response {
    reply(200, "application/json", v.to_string().into_bytes())
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Request {
    name: String,
    new_name: String,
    start: f64,
    end: f64,
    /// (índice de pista de audio, volumen 0..2)
    tracks: Vec<(usize, f32)>,
    config: Option<Config>,
    fav: bool,
    cmd: String,
}

pub struct Track {
    pub index: usize,
    pub name: String,
}

/// Nombre de fichero sin rutas: la interfaz nunca puede salir de la carpeta de clips.
fn clip_path(cfg: &Config, name: &str) -> Result<PathBuf> {
    if name.contains(['/', '\\', ':']) || name.contains("..") || !name.ends_with(".mp4") {
        bail!("nombre no válido");
    }
    Ok(cfg.carpeta.join(name))
}

fn cache(cfg: &Config) -> PathBuf {
    let p = cfg.carpeta.join(".cache");
    let _ = std::fs::create_dir_all(&p);
    p
}

pub fn probe(file: &Path) -> Result<(f64, Vec<Track>)> {
    let out = ffmpeg().args(["-loglevel", "info", "-i"]).arg(file).output()?;
    let text = String::from_utf8_lossy(&out.stderr);
    let mut duration = 0.0;
    let mut tracks: Vec<Track> = Vec::new();
    let mut in_audio = false;
    for line in text.lines().map(str::trim) {
        if let Some(d) = line.strip_prefix("Duration: ") {
            duration = d.split(',').next().unwrap_or("").split(':')
                .fold(0.0, |acc, x| acc * 60.0 + x.parse::<f64>().unwrap_or(0.0));
        } else if line.starts_with("Stream #") {
            in_audio = line.contains("Audio:");
            if in_audio {
                let index = tracks.len();
                tracks.push(Track { index, name: format!("Pista {}", index + 1) });
            }
        } else if in_audio && line.starts_with("handler_name") {
            if let (Some((_, v)), Some(t)) = (line.split_once(':'), tracks.last_mut()) {
                if v.trim() != "SoundHandler" {
                    t.name = v.trim().to_string();
                }
            }
        }
    }
    if duration <= 0.0 {
        bail!("no se pudo leer el vídeo");
    }
    Ok((duration, tracks))
}

/// Las pistas reales (la "Mezcla" se vuelve a generar al exportar).
fn sources(tracks: Vec<Track>) -> Vec<Track> {
    let has_others = tracks.len() > 1;
    tracks.into_iter().filter(|t| !(has_others && t.name == "Mezcla")).collect()
}

/// Recorta y remezcla. El vídeo no se recodifica. `tracks` vacío = clip sin sonido.
pub fn export(input: &Path, out: &Path, start: f64, end: f64, tracks: &[(usize, f32)]) -> Result<()> {
    if !(start >= 0.0 && end > start) {
        bail!("el final tiene que ser mayor que el inicio");
    }
    let (_, found) = probe(input)?;
    let mut c = ffmpeg();
    c.arg("-n").arg("-ss").arg(format!("{start:.3}")).arg("-i").arg(input);
    c.arg("-t").arg(format!("{:.3}", end - start));
    c.args(["-map", "0:v"]);
    let n = tracks.len();
    let mut titles = Vec::new();
    if n > 0 {
        let mut graph = Vec::new();
        for (k, (index, volume)) in tracks.iter().enumerate() {
            if !found.iter().any(|t| t.index == *index) {
                bail!("pista inexistente");
            }
            let v = volume.clamp(0.0, 2.0);
            let split = if n > 1 { format!(",asplit=2[m{k}][s{k}]") } else { format!("[s{k}]") };
            graph.push(format!("[0:a:{index}]volume={v}{split}"));
        }
        if n > 1 {
            let inputs: String = (0..n).map(|k| format!("[m{k}]")).collect();
            graph.push(format!("{inputs}amix=inputs={n}:normalize=0,alimiter=limit=0.95[mix]"));
            titles.push("Mezcla".to_string());
        }
        c.arg("-filter_complex").arg(graph.join(";"));
        if n > 1 {
            c.args(["-map", "[mix]"]);
        }
        for (k, (index, _)) in tracks.iter().enumerate() {
            c.arg("-map").arg(format!("[s{k}]"));
            titles.push(found[*index].name.clone());
        }
        c.args(["-c:a", "aac", "-b:a", "160k"]);
    }
    for (i, t) in titles.iter().enumerate() {
        c.arg(format!("-metadata:s:a:{i}")).arg(format!("handler_name={t}"));
    }
    clip::run(c.args(["-c:v", "copy", "-movflags", "+faststart"]).arg(out))
}

/// Estado de la subida en curso (solo hay una a la vez).
#[derive(Clone, Default, serde::Serialize)]
struct Job {
    running: bool,
    phase: String,
    pct: f32,
    url: Option<String>,
    error: Option<String>,
}
static JOB: Mutex<Job> = Mutex::new(Job { running: false, phase: String::new(), pct: 0.0, url: None, error: None });
static CANCEL: AtomicBool = AtomicBool::new(false);

fn job(f: impl FnOnce(&mut Job)) {
    f(&mut JOB.lock().unwrap());
}

/// Primera línea de texto, sin HTML (ni CSS/JS de páginas de error) y con tope.
fn short(text: &str) -> String {
    let mut t = text.to_string();
    for tag in ["style", "script"] {
        while let (Some(i), Some(j)) = (t.to_lowercase().find(&format!("<{tag}")), t.to_lowercase().find(&format!("</{tag}>"))) {
            if j < i {
                break;
            }
            t.replace_range(i..j + tag.len() + 3, "");
        }
    }
    let mut plain = String::new();
    let mut in_tag = false;
    for c in t.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => plain.push(c),
            _ => {}
        }
    }
    let line = plain.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("error desconocido");
    line.chars().take(160).collect()
}

/// Versión ligera para subir rápido: 720p, 6 Mbps, todas las pistas de audio.
fn compress(input: &Path, out: &Path) -> Result<()> {
    let base = |enc: &[&str]| {
        let mut c = ffmpeg();
        c.arg("-y").arg("-i").arg(input).args(["-map", "0", "-vf", "scale=-2:'min(720,ih)'"]);
        c.args(enc).args(["-c:a", "copy", "-movflags", "+faststart"]).arg(out);
        c
    };
    // NVENC si hay tarjeta Nvidia; si no, CPU.
    if clip::run(&mut base(&["-c:v", "h264_nvenc", "-preset", "p4", "-b:v", "6M", "-maxrate", "8M", "-bufsize", "12M"])).is_ok() {
        return Ok(());
    }
    clip::run(&mut base(&["-c:v", "libx264", "-preset", "veryfast", "-crf", "26", "-pix_fmt", "yuv420p"]))
}

/// Prepara una copia de menos de 10 MB (límite de Discord) y la deja en el portapapeles.
fn discord_copy(cfg: &Config, name: &str) -> Result<f64> {
    let input = clip_path(cfg, name)?;
    let (duration, tracks) = probe(&input)?;
    let dir = cache(cfg);
    let out = dir.join(format!("discord_{name}"));
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with("discord_") {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let audio_bps = if tracks.is_empty() { 0.0 } else { 96_000.0 };
    let mut video_bps = ((9.0 * 1024.0 * 1024.0 * 8.0 / duration - audio_bps) * 0.93).clamp(120_000.0, 8_000_000.0);
    for _ in 0..3 {
        let height = if video_bps >= 1_800_000.0 { 720 } else if video_bps >= 900_000.0 { 480 } else { 360 };
        let rate = format!("{}", video_bps as u64);
        let buf = format!("{}", video_bps as u64 * 2);
        let encode = |codec: &[&str]| {
            let mut c = ffmpeg();
            c.arg("-y").arg("-i").arg(&input).args(["-map", "0:v"]);
            if !tracks.is_empty() {
                c.args(["-map", "0:a:0", "-c:a", "aac", "-b:a", "96k", "-ac", "2"]);
            }
            c.arg("-vf").arg(format!("scale=-2:'min({height},ih)'"));
            c.args(codec).args(["-b:v", &rate, "-maxrate", &rate, "-bufsize", &buf, "-movflags", "+faststart"]).arg(&out);
            clip::run(&mut c)
        };
        if encode(&["-c:v", "h264_nvenc", "-preset", "p4", "-rc", "cbr"]).is_err() {
            encode(&["-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p"])?;
        }
        let size = std::fs::metadata(&out)?.len();
        if size <= 10 * 1024 * 1024 - 300_000 {
            crate::platform_copy_file(&out)?;
            return Ok((size as f64 / 1_048_576.0 * 10.0).round() / 10.0);
        }
        video_bps *= 0.75;
    }
    bail!("no se pudo reducir el clip a menos de 10 MB")
}

fn upload(cfg: &Config, file: &Path) -> Result<String> {
    use std::process::Stdio;
    let (endpoint, time) = if cfg.compartir == "permanente" {
        ("https://catbox.moe/user/api.php", None)
    } else {
        ("https://litterbox.catbox.moe/resources/internals/api.php", Some("72h"))
    };
    let dir = file.parent().context("ruta")?;
    let name = file.file_name().context("ruta")?.to_string_lossy().into_owned();
    let mut c = std::process::Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.current_dir(dir)
        .args(["--progress-bar", "--show-error", "--connect-timeout", "20", "--max-time", "1800", "-w", "\n%{http_code}"])
        .args(["--form-string", "reqtype=fileupload"]);
    if let Some(t) = time {
        c.args(["--form-string", &format!("time={t}")]);
    }
    c.arg("-F").arg(format!("fileToUpload=@\"{name}\"")).arg(endpoint);
    let mut child = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()
        .context("no se pudo ejecutar curl (viene con Windows 10/11)")?;
    let mut stderr = child.stderr.take().context("stderr")?;
    let mut stdout = child.stdout.take().context("stdout")?;
    let progress = std::thread::spawn(move || {
        let mut all = String::new();
        let mut buf = [0u8; 512];
        while let Ok(n) = stderr.read(&mut buf) {
            if n == 0 {
                break;
            }
            all.push_str(&String::from_utf8_lossy(&buf[..n]));
            if all.len() > 4096 {
                all.drain(..all.len() - 1024);
            }
            // La barra de curl termina en "  37.5%"
            if let Some(p) = all.rfind('%') {
                let num: String = all[..p].chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
                if let Ok(v) = num.chars().rev().collect::<String>().parse::<f32>() {
                    job(|j| j.pct = v);
                }
            }
        }
        all
    });
    let body = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let status = loop {
        if CANCEL.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("cancelado");
        }
        match child.try_wait()? {
            Some(s) => break s,
            None => std::thread::sleep(std::time::Duration::from_millis(200)),
        }
    };
    let raw = body.join().unwrap_or_default();
    let err = progress.join().unwrap_or_default();
    // curl añade el código HTTP en la última línea (-w).
    let (text, code) = match raw.trim_end().rsplit_once('\n') {
        Some((b, c)) if c.trim().parse::<u16>().is_ok() => (b.trim().to_string(), c.trim().to_string()),
        _ => (raw.trim().to_string(), String::new()),
    };
    if status.success() && text.starts_with("https://") {
        return Ok(text);
    }
    if status.success() && !code.is_empty() {
        bail!("El servicio gratuito de enlaces está fallando ahora mismo (error {code}). Prueba más tarde o usa «Copiar para Discord».");
    }
    let detail = err.rsplit(['\r', '\n']).find(|l| l.contains("curl:")).unwrap_or("sin respuesta del servidor");
    bail!("No se pudo subir el clip ({})", short(detail))
}

fn share_job(cfg: Config, name: String) {
    let run = || -> Result<String> {
        let input = clip_path(&cfg, &name)?;
        let mut file = input.clone();
        if cfg.compartir_calidad != "original" {
            job(|j| j.phase = "Preparando el clip…".into());
            file = cache(&cfg).join(format!("share_{name}"));
            compress(&input, &file)?;
        }
        job(|j| { j.phase = "Subiendo…".into(); j.pct = 0.0 });
        let result = upload(&cfg, &file);
        if file != input {
            let _ = std::fs::remove_file(&file);
        }
        result
    };
    let result = run();
    job(|j| {
        j.running = false;
        match result {
            Ok(u) => j.url = Some(u),
            Err(e) => j.error = Some(short(&format!("{e:#}"))),
        }
    });
}

/// Juegos para «Ajustes personalizados»: los vistos, los añadidos a mano y los ya personalizados.
fn game_list(cfg: &Config) -> Value {
    let mut all = crate::games::load();
    for exe in cfg.juegos.iter().chain(cfg.perfiles.iter().map(|p| &p.exe)) {
        all.entry(config::game_key(exe)).or_insert_with(|| crate::games::pretty("", exe));
    }
    let mut list: Vec<(String, String)> = all
        .into_iter()
        .map(|(exe, name)| (cfg.custom_name(&exe).map(String::from).unwrap_or(name), exe))
        .collect();
    list.sort_by_key(|(name, _)| name.to_lowercase());
    json!(list.into_iter().map(|(nombre, exe)| json!({"exe": exe, "nombre": nombre})).collect::<Vec<_>>())
}

fn list(cfg: &Config) -> Value {
    let mut v: Vec<_> = std::fs::read_dir(&cfg.carpeta)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "mp4"))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            let time = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            Some((time, e.file_name().to_string_lossy().into_owned(), m.len()))
        })
        .collect();
    v.sort_by(|a, b| b.cmp(a));
    let meta = crate::meta::load(&cfg.carpeta);
    v.into_iter()
        .map(|(time, name, size)| {
            let m = meta.get(&name).cloned().unwrap_or_default();
            json!({"name": name, "size": size, "time": time, "fav": m.fav, "sesion": m.sesion, "marcadores": m.marcadores})
        })
        .collect()
}

fn status() -> Value {
    let path = config::base_dir().join("estado.json");
    let fresh = std::fs::metadata(&path)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 8));
    fresh
        .then(|| std::fs::read_to_string(path).ok())
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({"activo": false}))
}

fn api(action: &str, r: Request) -> Result<Response> {
    let mut cfg = Config::load()?;
    Ok(match action {
        "list" => ok(list(&cfg)),
        "status" => ok(status()),
        "config" => ok(serde_json::to_value(&cfg)?),
        "windows" => ok(json!(crate::platform_windows())),
        "save_config" => {
            let new = r.config.context("sin datos")?.sanitize();
            let a = config::parse_key(&new.tecla_clip).map_err(anyhow::Error::msg)?;
            let b = config::parse_key(&new.tecla_marcar_juego).map_err(anyhow::Error::msg)?;
            // Push to talk y «guardar sesión» pueden quedarse sin tecla (cadena vacía).
            for k in [&new.tecla_ptt, &new.tecla_ptt2] {
                if !k.is_empty() {
                    config::parse_key_any(k).map_err(anyhow::Error::msg)?;
                }
            }
            let mut keys = vec![a, b];
            if !new.tecla_sesion.is_empty() {
                keys.push(config::parse_key(&new.tecla_sesion).map_err(anyhow::Error::msg)?);
            }
            if (0..keys.len()).any(|i| keys[i + 1..].contains(&keys[i])) {
                bail!("las teclas no pueden repetirse");
            }
            std::fs::create_dir_all(&new.carpeta)?;
            new.save()?;
            ok(json!({}))
        }
        "info" => {
            let (duration, tracks) = probe(&clip_path(&cfg, &r.name)?)?;
            let tracks: Vec<Value> = sources(tracks).iter().map(|t| json!({"index": t.index, "name": t.name})).collect();
            ok(json!({"duration": duration, "tracks": tracks}))
        }
        "export" => {
            let input = clip_path(&cfg, &r.name)?;
            let stem = r.name.trim_end_matches(".mp4");
            let name = (1..)
                .map(|i| format!("{stem}_editado{i}.mp4"))
                .find(|n| !cfg.carpeta.join(n).exists())
                .context("sin nombre libre")?;
            export(&input, &cfg.carpeta.join(&name), r.start, r.end, &r.tracks)?;
            ok(json!({"name": name}))
        }
        "rename" => {
            let clean: String = r.new_name.trim().chars().filter(|c| !"<>:\"/\\|?*".contains(*c)).collect();
            if clean.is_empty() {
                bail!("escribe un nombre");
            }
            let name = format!("{}.mp4", clean.trim_end_matches(".mp4"));
            let to = clip_path(&cfg, &name)?;
            if to.exists() {
                bail!("ya existe un clip con ese nombre");
            }
            std::fs::rename(clip_path(&cfg, &r.name)?, to)?;
            crate::meta::update(&cfg.carpeta, |m| {
                if let Some(e) = m.remove(&r.name) {
                    m.insert(name.clone(), e);
                }
            });
            ok(json!({"name": name}))
        }
        "delete" => {
            std::fs::remove_file(clip_path(&cfg, &r.name)?)?;
            crate::meta::update(&cfg.carpeta, |m| {
                m.remove(&r.name);
            });
            ok(json!({}))
        }
        "fav" => {
            clip_path(&cfg, &r.name)?;
            crate::meta::update(&cfg.carpeta, |m| m.entry(r.name.clone()).or_default().fav = r.fav);
            ok(json!({}))
        }
        "comando" => {
            // La interfaz y el programa en segundo plano son procesos distintos: se hablan con un fichero.
            if !["toggle", "start", "stop", "cut", "quit", "pause"].contains(&r.cmd.as_str()) {
                bail!("comando no válido");
            }
            std::fs::write(config::base_dir().join("comando.txt"), &r.cmd)?;
            ok(json!({}))
        }
        "pick_folder" => ok(json!({"path": crate::platform_pick_folder()})),
        "share_start" => {
            clip_path(&cfg, &r.name)?;
            let mut j = JOB.lock().unwrap();
            if j.running {
                bail!("ya hay una subida en curso");
            }
            *j = Job { running: true, phase: "Preparando el clip…".into(), ..Default::default() };
            CANCEL.store(false, Ordering::SeqCst);
            let name = r.name.clone();
            std::thread::spawn(move || share_job(cfg, name));
            ok(json!({}))
        }
        "copy_discord" => ok(json!({"mb": discord_copy(&cfg, &r.name)?})),
        "share_status" => ok(serde_json::to_value(JOB.lock().unwrap().clone())?),
        "share_cancel" => {
            CANCEL.store(true, Ordering::SeqCst);
            ok(json!({}))
        }
        "juegos" => ok(game_list(&cfg)),
        "juego_borrar" => {
            let key = config::game_key(&r.name);
            crate::games::remove(&key);
            cfg.perfiles.retain(|p| p.exe != key);
            cfg.juegos.retain(|g| config::game_key(g) != key);
            if r.cmd == "ignorar" && !cfg.ignorar.iter().any(|g| config::game_key(g) == key) {
                cfg.ignorar.push(key);
            }
            cfg.save()?;
            ok(json!({}))
        }
        "mics" => ok(json!(crate::platform_mics())),
        "informe" => {
            let f = crate::log::report()?;
            crate::platform_reveal(&f, true);
            ok(json!({"path": f.to_string_lossy()}))
        }
        "autostart" => ok(json!({"mode": crate::platform_autostart(if r.cmd.is_empty() { None } else { Some(r.cmd.as_str()) })})),
        "lang" => {
            let choice = config::Config::load().map(|c| c.idioma).unwrap_or_default();
            ok(json!({"lang": crate::i18n::resolve(&choice), "table": crate::i18n::table()}))
        }
        "admin" => ok(json!({"on": crate::platform_admin(if r.cmd.is_empty() { None } else { Some(r.cmd == "on") })})),
        "version" => ok(json!({"v": crate::log::VERSION})),
        "update_check" => {
            let i = crate::update::check()?;
            ok(json!({"actual": i.current, "ultima": i.latest, "nueva": i.newer, "notas": i.notes, "archivo": i.asset.is_some()}))
        }
        "update_apply" => {
            crate::update::apply()?;
            ok(json!({}))
        }
        "encoders" => ok(json!({"lista": clip::encoders(), "mejor": clip::best_h264()})),
        "test_sound" => {
            crate::platform_test_sound(cfg.volumen_aviso);
            ok(json!({}))
        }
        // En el reproductor del sistema: ahí Discord sí capta el sonido al compartir la ventana.
        "abrir" => {
            crate::platform_reveal(&clip_path(&cfg, &r.name)?, false);
            ok(json!({}))
        }
        "reveal" => {
            let path = if r.name.is_empty() { std::mem::take(&mut cfg.carpeta) } else { clip_path(&cfg, &r.name)? };
            crate::platform_reveal(&path, !r.name.is_empty());
            ok(json!({}))
        }
        _ => reply(404, "text/plain", Vec::new()),
    })
}

/// Sirve un fichero con soporte de rangos (necesario para que el vídeo se pueda mover).
fn serve(path: &Path, kind: &str, range: Option<&str>) -> Result<Response> {
    const CHUNK: u64 = 4 << 20;
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    let range = range.and_then(|r| r.strip_prefix("bytes=")).and_then(|r| r.split_once('-'));
    let (start, end) = match range {
        Some((a, b)) => {
            let start = a.parse::<u64>().unwrap_or(0).min(len.saturating_sub(1));
            let end = b.parse::<u64>().unwrap_or(u64::MAX).min(len.saturating_sub(1));
            (start, end.min(start + CHUNK - 1))
        }
        None => (0, len.saturating_sub(1)),
    };
    let mut body = vec![0; (end + 1).saturating_sub(start) as usize];
    f.seek(SeekFrom::Start(start))?;
    f.read_exact(&mut body)?;
    let mut res = reply(if range.is_some() { 206 } else { 200 }, kind, body);
    res.headers.push(("Accept-Ranges", "bytes".into()));
    if range.is_some() {
        res.headers.push(("Content-Range", format!("bytes {start}-{end}/{len}")));
    }
    Ok(res)
}

/// Rutas: / , /api/<acción>, /video/<nombre>, /thumb/<nombre>, /audio/<pista>/<nombre>
fn route(path: &str, range: Option<&str>, body: &[u8]) -> Result<Response> {
    let path = percent_decode(path.split('?').next().unwrap_or("").trim_start_matches('/'));
    let (kind, rest) = path.split_once('/').unwrap_or((path.as_str(), ""));
    Ok(match kind {
        "" => reply(200, "text/html; charset=utf-8", HTML.as_bytes().to_vec()),
        "api" => {
            let request = if body.is_empty() { Request::default() } else { serde_json::from_slice(body)? };
            api(rest, request)?
        }
        "video" => serve(&clip_path(&Config::load()?, rest)?, "video/mp4", range)?,
        "cover" => match crate::cover::cover_file(&config::base_dir(), rest) {
            Some(p) => serve(&p, "image/jpeg", None)?,
            None => reply(404, "text/plain", Vec::new()),
        },
        "thumb" => {
            let cfg = Config::load()?;
            let input = clip_path(&cfg, rest)?;
            let out = cache(&cfg).join(format!("{rest}.jpg"));
            if !out.exists() {
                let mut c = ffmpeg();
                c.arg("-y").arg("-i").arg(&input);
                clip::run(c.args(["-frames:v", "1", "-vf", "scale=384:-2"]).arg(&out))?;
            }
            serve(&out, "image/jpeg", None)?
        }
        "audio" => {
            let cfg = Config::load()?;
            let (index, name) = rest.split_once('/').context("ruta")?;
            let index: usize = index.parse()?;
            let input = clip_path(&cfg, name)?;
            let size = std::fs::metadata(&input)?.len();
            let out = cache(&cfg).join(format!("{name}.{size}.{index}.m4a"));
            if !out.exists() {
                let mut c = ffmpeg();
                c.arg("-y").arg("-i").arg(&input).arg("-map").arg(format!("0:a:{index}"));
                clip::run(c.args(["-c", "copy", "-f", "mp4"]).arg(&out))?;
            }
            serve(&out, "audio/mp4", range)?
        }
        _ => reply(404, "text/plain", Vec::new()),
    })
}

pub fn handle(path: &str, range: Option<&str>, body: &[u8]) -> Response {
    route(path, range, body).unwrap_or_else(|e| {
        #[cfg(not(windows))]
        eprintln!("{path}: {e:#}");
        // Los fallos de las acciones de la ventana quedan en el registro (salvo los de vídeo en curso).
        if path.contains("/api/") {
            crate::log::error(&format!("{}: {e:#}", path.rsplit("/api/").next().unwrap_or(path)));
        }
        reply(500, "text/plain; charset=utf-8", format!("{e:#}").into_bytes())
    })
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Servidor HTTP solo local. El vídeo se sirve así (y no con un protocolo propio del
/// navegador) porque los saltos en la línea de tiempo necesitan peticiones Range fiables.
/// La dirección lleva un código aleatorio: ninguna otra página o programa puede usarla.
pub fn serve_http(listener: std::net::TcpListener, token: String) {
    use std::io::{BufRead, BufReader, Write};
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    let prefix = format!("/{token}/");
    for stream in listener.incoming().flatten() {
        let prefix = prefix.clone();
        std::thread::spawn(move || -> Option<()> {
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(30)));
            let mut reader = BufReader::new(stream);
            let mut first = String::new();
            reader.read_line(&mut first).ok()?;
            let (mut range, mut len, mut host) = (None, 0usize, String::new());
            loop {
                let mut l = String::new();
                reader.read_line(&mut l).ok()?;
                if l.trim().is_empty() {
                    break;
                }
                let (k, v) = l.split_once(':')?;
                match k.to_ascii_lowercase().as_str() {
                    "range" => range = Some(v.trim().to_string()),
                    "content-length" => len = v.trim().parse().ok()?,
                    "host" => host = v.trim().to_string(),
                    _ => {}
                }
            }
            let mut body = vec![0; len.min(1 << 20)];
            reader.read_exact(&mut body).ok()?;
            let target = first.split(' ').nth(1)?;
            let host_ok = host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}");
            let r = match target.strip_prefix(&prefix[..prefix.len() - 1]) {
                Some(rest) if host_ok && rest.starts_with('/') => handle(rest, range.as_deref(), &body),
                _ => reply(404, "text/plain", Vec::new()),
            };
            let text = match r.status { 200 => "OK", 206 => "Partial Content", 404 => "Not Found", _ => "Error" };
            let mut head = format!("HTTP/1.1 {} {text}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n", r.status, r.body.len());
            for (k, v) in r.headers {
                head += &format!("{k}: {v}\r\n");
            }
            let s = reader.get_mut();
            s.write_all(format!("{head}\r\n").as_bytes()).ok()?;
            s.write_all(&r.body).ok()
        });
    }
}

/// Dirección local con código aleatorio, p. ej. http://127.0.0.1:47831/ab12.../
pub fn start_local_server(preferred_port: u16) -> Option<String> {
    use std::hash::{BuildHasher, Hasher};
    let listener = std::net::TcpListener::bind(("127.0.0.1", preferred_port))
        .or_else(|_| std::net::TcpListener::bind(("127.0.0.1", 0)))
        .ok()?;
    let port = listener.local_addr().ok()?.port();
    let random = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    let token = format!("{:016x}{:016x}", random(), random());
    let url = format!("http://127.0.0.1:{port}/{token}/");
    std::thread::spawn(move || serve_http(listener, token));
    Some(url)
}

/// Solo para probar la interfaz en un navegador durante el desarrollo.
#[cfg(not(windows))]
pub fn dev_server() {
    let listener = std::net::TcpListener::bind("127.0.0.1:8765").unwrap();
    serve_http(listener, "dev".into());
}
