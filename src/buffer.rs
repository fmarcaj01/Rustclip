//! Buffers circulares en RAM para vídeo (MPEG-TS) y audio (PCM s16 48 kHz estéreo).
use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const TS: usize = 188;
const BYTES_PER_SEC: u64 = 48_000 * 4;

pub(crate) struct Segment {
    start: Instant,
    /// Compartido con las copias para guardar clips: así el bloqueo del buffer dura microsegundos.
    data: Arc<Vec<u8>>,
}

/// Vídeo del buffer en RAM listo para escribir, sin haber copiado los megas de los segmentos.
pub struct RamVideo {
    head: Vec<u8>,
    parts: Vec<Arc<Vec<u8>>>,
}

impl RamVideo {
    pub fn write_to(&self, path: &Path) -> std::io::Result<()> {
        use std::io::Write;
        let mut f = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(path)?);
        f.write_all(&self.head)?;
        for p in &self.parts {
            f.write_all(p)?;
        }
        f.flush()
    }

    pub fn len(&self) -> usize {
        self.head.len() + self.parts.iter().map(|p| p.len()).sum::<usize>()
    }
}

#[derive(Default)]
pub struct VideoRing {
    pub(crate) segments: VecDeque<Segment>,
    pending: Vec<u8>,
    pat: Vec<u8>,
    pmt: Vec<u8>,
    pmt_pid: Option<u16>,
    last: Option<Instant>,
}

impl VideoRing {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Añade bytes del flujo TS. Cada segmento empieza en un keyframe.
    pub fn push(&mut self, bytes: &[u8], now: Instant, keep: Duration) {
        self.pending.extend_from_slice(bytes);
        self.last = Some(now);
        let mut pos = 0;
        while pos + TS <= self.pending.len() {
            if self.pending[pos] != 0x47 {
                pos += 1;
                continue;
            }
            let p = &self.pending[pos..pos + TS];
            let pid = u16::from_be_bytes([p[1] & 0x1f, p[2]]);
            if pid == 0 {
                self.pmt_pid = parse_pat(p).or(self.pmt_pid);
                self.pat = p.to_vec();
            } else if Some(pid) == self.pmt_pid {
                self.pmt = p.to_vec();
            } else {
                // random_access_indicator = keyframe
                if p[3] & 0x20 != 0 && p[4] > 0 && p[5] & 0x40 != 0 {
                    self.segments.push_back(Segment { start: now, data: Arc::new(Vec::new()) });
                }
                if let Some(s) = self.segments.back_mut() {
                    // Si una copia en curso aún lo comparte, solo se duplica este segmento (~1 MB).
                    Arc::make_mut(&mut s.data).extend_from_slice(p);
                }
            }
            pos += TS;
        }
        self.pending.drain(..pos);
        // Se descarta el primer segmento solo si el siguiente ya cubre toda la ventana.
        while self.segments.len() > 1 && now.duration_since(self.segments[1].start) >= keep {
            self.segments.pop_front();
        }
    }

    /// Devuelve (instante inicial, instante final, fichero TS completo).
    pub fn snapshot(&self) -> Option<(Instant, Instant, RamVideo)> {
        let start = self.segments.front()?.start;
        let mut head = self.pat.clone();
        head.extend_from_slice(&self.pmt);
        let parts = self.segments.iter().map(|s| s.data.clone()).collect();
        Some((start, self.last?, RamVideo { head, parts }))
    }
}

fn parse_pat(p: &[u8]) -> Option<u16> {
    if p[1] & 0x40 == 0 {
        return None;
    }
    let mut i = 4;
    if p[3] & 0x20 != 0 {
        i += 1 + p[4] as usize;
    }
    i += 1 + *p.get(i)? as usize; // pointer_field
    let mut e = i + 8;
    while e + 4 <= p.len() {
        if u16::from_be_bytes([p[e], p[e + 1]]) != 0 {
            return Some(u16::from_be_bytes([p[e + 2] & 0x1f, p[e + 3]]));
        }
        e += 4;
    }
    None
}

fn to_bytes(d: Duration) -> usize {
    ((d.as_micros() as u64 * BYTES_PER_SEC / 1_000_000) & !3) as usize
}

fn duration_of(len: usize) -> Duration {
    Duration::from_micros(len as u64 * 1_000_000 / BYTES_PER_SEC)
}

#[derive(Default)]
pub struct AudioRing {
    chunks: VecDeque<(Instant, Arc<Vec<u8>>)>,
}

/// Trozo de audio ya elegido pero sin copiar: se convierte en PCM fuera de los bloqueos.
pub struct AudioView {
    chunks: Vec<(Instant, Arc<Vec<u8>>)>,
    from: Instant,
    to: Instant,
}

impl AudioView {
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    pub fn render(&self) -> Vec<u8> {
        render_chunks(self.chunks.iter().map(|(s, d)| (s, d.as_slice())), self.from, self.to)
    }
}

fn render_chunks<'a>(chunks: impl Iterator<Item = (&'a Instant, &'a [u8])>, from: Instant, to: Instant) -> Vec<u8> {
    let mut out = vec![0u8; to_bytes(to.saturating_duration_since(from))];
    for (start, data) in chunks {
        let (dst, src) = if *start >= from {
            (to_bytes(*start - from), 0)
        } else {
            (0, to_bytes(from - *start))
        };
        if dst >= out.len() || src >= data.len() {
            continue;
        }
        let n = (out.len() - dst).min(data.len() - src);
        out[dst..dst + n].copy_from_slice(&data[src..src + n]);
    }
    out
}

impl AudioRing {
    /// `now` es el momento en que se leyó el bloque (su final).
    pub fn push(&mut self, data: Vec<u8>, now: Instant, keep: Duration) {
        if data.is_empty() {
            return;
        }
        let mut start = now.checked_sub(duration_of(data.len())).unwrap_or(now);
        if let Some((s, d)) = self.chunks.back() {
            let end = *s + duration_of(d.len());
            let gap = if start > end { start - end } else { end - start };
            // Pequeñas variaciones del reloj: se pega al bloque anterior.
            if gap < Duration::from_millis(100) {
                start = end;
            }
        }
        self.chunks.push_back((start, Arc::new(data)));
        while self.chunks.front().is_some_and(|(s, _)| now.duration_since(*s) > keep) {
            self.chunks.pop_front();
        }
    }

    /// PCM exactamente de `from` a `to`, rellenando huecos con silencio.
    pub fn render(&self, from: Instant, to: Instant) -> Vec<u8> {
        render_chunks(self.chunks.iter().map(|(s, d)| (s, d.as_slice())), from, to)
    }

    /// Lo mismo pero sin copiar: solo se apuntan los trozos (barato, se puede hacer con el bloqueo).
    pub fn view(&self, from: Instant, to: Instant) -> AudioView {
        let chunks = self.chunks.iter().filter(|(s, d)| *s < to && *s + duration_of(d.len()) > from).cloned().collect();
        AudioView { chunks, from, to }
    }
}


// ---------------------------------------------------------------------------------------------
// Buffers en disco: para duraciones largas (más de 1 minuto) y para sesiones completas.
// El vídeo se guarda en bloques de ~10 s (TS autocontenidos); el audio, en bloques de 10 s de PCM
// colocados por su marca de tiempo (lo que falta es silencio).
// ---------------------------------------------------------------------------------------------

const BLOCK: Duration = Duration::from_secs(10);
const PCM_BLOCK: usize = 10 * BYTES_PER_SEC as usize;
/// Por encima de esto el buffer deja de vivir en RAM.
pub const MAX_RAM: Duration = Duration::from_secs(60);

static SEQ: AtomicU64 = AtomicU64::new(0);

fn unique(root: &Path, prefix: &str) -> PathBuf {
    let d = root.join(format!("{prefix}{}", SEQ.fetch_add(1, Ordering::SeqCst)));
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Enlace duro (instantáneo) o, si no se puede, copia.
fn link_or_copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::hard_link(from, to).or_else(|_| std::fs::copy(from, to).map(|_| ()))
}

pub struct VideoDisk {
    dir: PathBuf,
    root: PathBuf,
    keep: Option<Duration>,
    n: u64,
    blocks: VecDeque<(Instant, PathBuf)>,
    cur: Vec<u8>,
    cur_start: Option<Instant>,
    pending: Vec<u8>,
    pat: Vec<u8>,
    pmt: Vec<u8>,
    pmt_pid: Option<u16>,
    last: Option<Instant>,
}

impl VideoDisk {
    pub fn new(root: &Path, keep: Option<Duration>) -> Self {
        Self {
            dir: unique(root, "v"),
            root: root.to_path_buf(),
            keep,
            n: 0,
            blocks: VecDeque::new(),
            cur: Vec::new(),
            cur_start: None,
            pending: Vec::new(),
            pat: Vec::new(),
            pmt: Vec::new(),
            pmt_pid: None,
            last: None,
        }
    }

    fn header(&self) -> Vec<u8> {
        let mut h = self.pat.clone();
        h.extend_from_slice(&self.pmt);
        h
    }

    fn flush(&mut self) {
        let Some(start) = self.cur_start.take() else { return };
        let path = self.dir.join(format!("b{}.ts", self.n));
        self.n += 1;
        let mut data = self.header();
        data.append(&mut self.cur);
        if std::fs::write(&path, data).is_ok() {
            self.blocks.push_back((start, path));
        }
    }

    pub fn push(&mut self, bytes: &[u8], now: Instant) {
        self.pending.extend_from_slice(bytes);
        self.last = Some(now);
        let mut pos = 0;
        while pos + TS <= self.pending.len() {
            if self.pending[pos] != 0x47 {
                pos += 1;
                continue;
            }
            let mut pk = [0u8; TS];
            pk.copy_from_slice(&self.pending[pos..pos + TS]);
            let p = &pk;
            let pid = u16::from_be_bytes([p[1] & 0x1f, p[2]]);
            if pid == 0 {
                self.pmt_pid = parse_pat(p).or(self.pmt_pid);
                self.pat = p.to_vec();
            } else if Some(pid) == self.pmt_pid {
                self.pmt = p.to_vec();
            } else {
                let key = p[3] & 0x20 != 0 && p[4] > 0 && p[5] & 0x40 != 0;
                if key && self.cur_start.is_some_and(|s| now.duration_since(s) >= BLOCK) {
                    self.flush();
                }
                if key && self.cur_start.is_none() {
                    self.cur_start = Some(now);
                }
                if self.cur_start.is_some() {
                    self.cur.extend_from_slice(p);
                }
            }
            pos += TS;
        }
        self.pending.drain(..pos);
        if let Some(keep) = self.keep {
            // Un bloque se borra cuando el siguiente ya cubre toda la ventana.
            while let Some(next) = self.blocks.get(1).map(|b| b.0).or(self.cur_start) {
                if self.blocks.is_empty() || now.duration_since(next) < keep {
                    break;
                }
                if let Some((_, p)) = self.blocks.pop_front() {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
    }

    pub fn started(&self) -> Option<Instant> {
        self.blocks.front().map(|b| b.0).or(self.cur_start)
    }

    /// Deja en `dest` enlaces a todos los bloques (y una copia del bloque en curso).
    /// Con `take` el buffer se vacía: la sesión pasa a ser del que llama.
    pub fn snapshot(&mut self, dest: &Path, take: bool) -> Option<(Instant, Instant, Vec<PathBuf>)> {
        let start = self.started()?;
        let end = self.last?;
        std::fs::create_dir_all(dest).ok()?;
        let mut files = Vec::new();
        for (i, (_, p)) in self.blocks.iter().enumerate() {
            let to = dest.join(format!("v{i:06}.ts"));
            link_or_copy(p, &to).ok()?;
            files.push(to);
        }
        if self.cur_start.is_some() && !self.cur.is_empty() {
            let to = dest.join(format!("v{:06}.ts", self.blocks.len()));
            let mut data = self.header();
            data.extend_from_slice(&self.cur);
            std::fs::write(&to, data).ok()?;
            files.push(to);
        }
        if take {
            for (_, p) in self.blocks.drain(..) {
                let _ = std::fs::remove_file(p);
            }
            self.cur.clear();
            self.cur_start = None;
        }
        Some((start, end, files))
    }
}

impl Drop for VideoDisk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Parte de un audio ya "planificado": o silencio, o un trozo de fichero.
pub enum PcmPart {
    Zeros(usize),
    File { path: PathBuf, skip: usize, len: usize },
}

pub struct PcmDisk {
    dir: PathBuf,
    keep: Option<Duration>,
    t0: Option<Instant>,
    end_pos: u64,
    cur_idx: u64,
    cur: Vec<u8>,
    dirty: bool,
    have: BTreeSet<u64>,
}

impl PcmDisk {
    pub fn new(root: &Path, keep: Option<Duration>) -> Self {
        Self { dir: unique(root, "a"), keep, t0: None, end_pos: 0, cur_idx: 0, cur: Vec::new(), dirty: false, have: BTreeSet::new() }
    }

    fn file(&self, idx: u64) -> PathBuf {
        self.dir.join(format!("a{idx}.pcm"))
    }

    fn select(&mut self, idx: u64) {
        if !self.cur.is_empty() && idx == self.cur_idx {
            return;
        }
        if self.dirty && !self.cur.is_empty() && std::fs::write(self.file(self.cur_idx), &self.cur).is_ok() {
            self.have.insert(self.cur_idx);
        }
        self.cur.clear();
        self.cur.resize(PCM_BLOCK, 0);
        self.cur_idx = idx;
        self.dirty = false;
    }

    pub fn push(&mut self, data: Vec<u8>, now: Instant) {
        if data.is_empty() {
            return;
        }
        let start = now.checked_sub(duration_of(data.len())).unwrap_or(now);
        let t0 = *self.t0.get_or_insert(start);
        let mut pos = to_bytes(start.saturating_duration_since(t0)) as u64;
        let end_t = t0 + duration_of(self.end_pos as usize);
        let gap = if start > end_t { start - end_t } else { end_t - start };
        if gap < Duration::from_millis(100) || pos < self.end_pos {
            pos = self.end_pos;
        }
        let mut done = 0;
        while done < data.len() {
            let p = pos + done as u64;
            let (idx, off) = (p / PCM_BLOCK as u64, (p % PCM_BLOCK as u64) as usize);
            let n = (PCM_BLOCK - off).min(data.len() - done);
            self.select(idx);
            self.cur[off..off + n].copy_from_slice(&data[done..done + n]);
            self.dirty = true;
            done += n;
        }
        self.end_pos = pos + data.len() as u64;
        if let Some(keep) = self.keep {
            let min = self.end_pos.saturating_sub(to_bytes(keep) as u64) / PCM_BLOCK as u64;
            let old: Vec<u64> = self.have.range(..min).copied().collect();
            for i in old {
                let _ = std::fs::remove_file(self.file(i));
                self.have.remove(&i);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.end_pos == 0
    }

    /// Plan para leer de `from` a `to`. Los ficheros usados quedan enlazados en `dest`.
    /// Con `take` se borran los bloques anteriores al final (la sesión sigue después).
    pub fn plan(&mut self, from: Instant, to: Instant, dest: &Path, take: bool) -> Vec<PcmPart> {
        let len = to_bytes(to.saturating_duration_since(from));
        let Some(t0) = self.t0 else { return vec![PcmPart::Zeros(len)] };
        let _ = std::fs::create_dir_all(dest);
        let mut parts: Vec<PcmPart> = Vec::new();
        let zeros = |parts: &mut Vec<PcmPart>, n: usize| match parts.last_mut() {
            Some(PcmPart::Zeros(z)) => *z += n,
            _ => parts.push(PcmPart::Zeros(n)),
        };
        let mut remaining = len;
        let mut pos = if from >= t0 { to_bytes(from - t0) } else { 0 };
        if from < t0 {
            let lead = to_bytes(t0 - from).min(remaining);
            zeros(&mut parts, lead);
            remaining -= lead;
        }
        let mut cur_copy: Option<PathBuf> = None;
        while remaining > 0 {
            let (idx, off) = ((pos / PCM_BLOCK) as u64, pos % PCM_BLOCK);
            let n = (PCM_BLOCK - off).min(remaining);
            let src = if idx == self.cur_idx && !self.cur.is_empty() {
                if cur_copy.is_none() {
                    let p = dest.join("cur.pcm");
                    if std::fs::write(&p, &self.cur).is_ok() {
                        cur_copy = Some(p);
                    }
                }
                cur_copy.clone()
            } else if self.have.contains(&idx) {
                let p = dest.join(format!("a{idx}.pcm"));
                link_or_copy(&self.file(idx), &p).ok().map(|_| p)
            } else {
                None
            };
            match src {
                Some(path) => parts.push(PcmPart::File { path, skip: off, len: n }),
                None => zeros(&mut parts, n),
            }
            pos += n;
            remaining -= n;
        }
        if take {
            let end_idx = (to_bytes(to.saturating_duration_since(t0)) / PCM_BLOCK) as u64;
            let old: Vec<u64> = self.have.range(..end_idx).copied().collect();
            for i in old {
                let _ = std::fs::remove_file(self.file(i));
                self.have.remove(&i);
            }
        }
        parts
    }
}

impl Drop for PcmDisk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Escribe las partes de un audio planificado en un único fichero PCM.
pub fn assemble(parts: &[PcmPart], out: &Path) -> std::io::Result<()> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let mut w = std::io::BufWriter::new(std::fs::File::create(out)?);
    let zeros = vec![0u8; 1 << 16];
    for part in parts {
        match part {
            PcmPart::Zeros(n) => {
                let mut n = *n;
                while n > 0 {
                    let k = n.min(zeros.len());
                    w.write_all(&zeros[..k])?;
                    n -= k;
                }
            }
            PcmPart::File { path, skip, len } => {
                let mut f = std::fs::File::open(path)?;
                f.seek(SeekFrom::Start(*skip as u64))?;
                std::io::copy(&mut f.take(*len as u64), &mut w)?;
            }
        }
    }
    w.flush()
}

/// Buffer de vídeo: en RAM (corto) o en disco (largo / sesión).
pub enum VideoBuf {
    Ram(VideoRing, Duration),
    Disk(VideoDisk),
}

impl Default for VideoBuf {
    fn default() -> Self {
        Self::Ram(VideoRing::default(), Duration::from_secs(60))
    }
}

impl VideoBuf {
    /// `keep = None`: sesión (no se borra nada).
    pub fn new(root: &Path, keep: Option<Duration>) -> Self {
        match keep {
            Some(k) if k <= MAX_RAM => Self::Ram(VideoRing::default(), k),
            _ => Self::Disk(VideoDisk::new(root, keep)),
        }
    }

    pub fn push(&mut self, bytes: &[u8], now: Instant) {
        match self {
            Self::Ram(r, keep) => r.push(bytes, now, *keep),
            Self::Disk(d) => d.push(bytes, now),
        }
    }

    pub fn is_session(&self) -> bool {
        matches!(self, Self::Disk(d) if d.keep.is_none())
    }

    pub fn started(&self) -> Option<Instant> {
        match self {
            Self::Ram(r, _) => r.segments.front().map(|s| s.start),
            Self::Disk(d) => d.started(),
        }
    }
}

/// Buffer de audio: en RAM o en disco, igual que el de vídeo.
pub enum AudioBuf {
    Ram(AudioRing, Duration),
    Disk(PcmDisk),
}

impl Default for AudioBuf {
    fn default() -> Self {
        Self::Ram(AudioRing::default(), Duration::from_secs(65))
    }
}

impl AudioBuf {
    pub fn new(root: &Path, keep: Option<Duration>) -> Self {
        match keep {
            Some(k) if k <= MAX_RAM => Self::Ram(AudioRing::default(), k + Duration::from_secs(5)),
            _ => Self::Disk(PcmDisk::new(root, keep.map(|k| k + Duration::from_secs(15)))),
        }
    }

    /// Vacía el buffer y lo vuelve a crear para una nueva grabación.
    pub fn clone_from_new(&mut self, root: &Path, keep: Option<Duration>) {
        *self = Self::new(root, keep);
    }

    pub fn push(&mut self, data: Vec<u8>, now: Instant) {
        match self {
            Self::Ram(r, keep) => r.push(data, now, *keep),
            Self::Disk(d) => d.push(data, now),
        }
    }
}

#[cfg(test)]
mod tests {
    fn key_packet(tag: u8) -> [u8; TS] {
        let mut p = [tag; TS];
        p[0] = 0x47;
        p[1] = 0x01; // PID 0x100: ni PAT ni PMT
        p[2] = 0x00;
        p[3] = 0x30; // con campo de adaptación
        p[4] = 7;
        p[5] = 0x40; // random access = keyframe
        p
    }

    #[test]
    fn copia_sin_bloquear() {
        let mut r = VideoRing::default();
        let t0 = Instant::now();
        for i in 0..4u8 {
            r.push(&key_packet(i), t0 + Duration::from_millis(500 * i as u64), Duration::from_secs(60));
        }
        let (_, _, snap) = r.snapshot().unwrap();
        let antes = snap.len();
        // Seguir grabando mientras la copia está en uso no la cambia.
        for i in 4..8u8 {
            r.push(&key_packet(i), t0 + Duration::from_millis(500 * i as u64), Duration::from_secs(60));
        }
        assert_eq!(snap.len(), antes);
        let f = std::env::temp_dir().join(format!("rc_ring_{}.ts", std::process::id()));
        snap.write_to(&f).unwrap();
        assert_eq!(std::fs::metadata(&f).unwrap().len() as usize, antes);
        let _ = std::fs::remove_file(f);
        assert!(r.snapshot().unwrap().2.len() > antes);
    }

    #[test]
    fn audio_view_igual_que_render() {
        let mut a = AudioRing::default();
        let t0 = Instant::now();
        for i in 0..20u64 {
            a.push(vec![(i + 1) as u8; to_bytes(Duration::from_millis(250))], t0 + Duration::from_millis(250 * (i + 1)), Duration::from_secs(60));
        }
        let (from, to) = (t0 + Duration::from_millis(1100), t0 + Duration::from_millis(4300));
        assert_eq!(a.view(from, to).render(), a.render(from, to));
    }

    use super::*;

    #[test]
    fn audio_rellena_huecos() {
        let t = Instant::now();
        let s = Duration::from_secs(1);
        let mut r = AudioRing::default();
        r.push(vec![1; BYTES_PER_SEC as usize], t + s, s * 60);
        r.push(vec![2; BYTES_PER_SEC as usize], t + s * 3, s * 60);
        let out = r.render(t, t + s * 3);
        assert_eq!(out.len(), 3 * BYTES_PER_SEC as usize);
        assert_eq!(out[10], 1);
        assert_eq!(out[BYTES_PER_SEC as usize + 10], 0);
        assert_eq!(out[2 * BYTES_PER_SEC as usize + 10], 2);
    }
}
