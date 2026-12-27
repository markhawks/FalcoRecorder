//! WAV files for real recordings: 24-bit PCM, written progressively.
//!
//! A recording goes to `NAME.wav.part`, opened exclusively and locked. The
//! header sizes are rewritten about once a second, so after a crash or power
//! loss the part file is a valid WAV up to that point and `recover` can
//! publish it. On a clean stop the file is synced and published as `NAME.wav`
//! through a hard link, which never replaces an existing file.
use std::{
    fs::{File, OpenOptions},
    io::{self, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::mpsc::Receiver,
    thread::JoinHandle,
};

const HEADER: u64 = 44;
const BYTES: u16 = 3;
/// RIFF sizes are 32-bit: stop well before 4 GiB.
const LIMIT: u64 = u32::MAX as u64 - 1024;
/// Formats accepted when reading: PipeWire's channel limit and a sane rate
/// range, so a damaged or hostile file cannot ask for huge buffers.
pub const MAX_CHANNELS: u16 = 64;
/// Most audio bytes a WAV can hold.
pub const MAX_DATA: u64 = LIMIT - HEADER;
const RATES: std::ops::RangeInclusive<u32> = 1000..=768_000;
pub const PART: &str = ".wav.part";

/// Messages from the capture side.
pub enum Msg {
    Format { rate: u32, channels: u16 },
    Samples(Vec<f32>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub path: PathBuf,
    pub frames: u64,
    pub rate: u32,
    pub channels: u16,
    /// Stopped at the WAV size limit.
    pub full: bool,
}

impl Saved {
    pub fn seconds(&self) -> f64 {
        self.frames as f64 / f64::from(self.rate.max(1))
    }
}

fn header(rate: u32, channels: u16, data: u32) -> [u8; HEADER as usize] {
    let align = channels.saturating_mul(BYTES);
    let mut h = [0u8; HEADER as usize];
    let mut put = |at: usize, b: &[u8]| h[at..at + b.len()].copy_from_slice(b);
    put(0, b"RIFF");
    put(4, &(36u32.saturating_add(data)).to_le_bytes());
    put(8, b"WAVEfmt ");
    put(16, &16u32.to_le_bytes());
    put(20, &1u16.to_le_bytes()); // PCM
    put(22, &channels.to_le_bytes());
    put(24, &rate.to_le_bytes());
    put(28, &rate.saturating_mul(u32::from(align)).to_le_bytes());
    put(32, &align.to_le_bytes());
    put(34, &(BYTES * 8).to_le_bytes());
    put(36, b"data");
    put(40, &data.to_le_bytes());
    h
}

fn sample(x: f32) -> [u8; 3] {
    let v = (f64::from(x).clamp(-1., 1.) * 8_388_607.).round() as i32;
    let b = v.to_le_bytes();
    [b[0], b[1], b[2]]
}

/// Header of a 32-bit float WAV.
pub fn float_header(rate: u32, channels: u16, data: u32) -> [u8; HEADER as usize] {
    let mut h = header(rate, channels, data);
    let align = channels.saturating_mul(4);
    h[20..22].copy_from_slice(&3u16.to_le_bytes());
    h[28..32].copy_from_slice(&rate.saturating_mul(u32::from(align)).to_le_bytes());
    h[32..34].copy_from_slice(&align.to_le_bytes());
    h[34..36].copy_from_slice(&32u16.to_le_bytes());
    h
}

/// Create `stem.wav.part` in `dir`, never reusing an existing name.
pub fn create(dir: &Path, stem: &str) -> io::Result<(File, PathBuf)> {
    std::fs::create_dir_all(dir)?;
    for n in 1..1000 {
        let name = if n == 1 {
            stem.to_string()
        } else {
            format!("{stem} ({n})")
        };
        if dir.join(format!("{name}.wav")).exists() {
            continue;
        }
        let path = dir.join(format!("{name}{PART}"));
        match OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(f) => {
                f.try_lock().map_err(io::Error::other)?;
                return Ok((f, path));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("no free file name"))
}

/// Publish `x.wav.part` as `x[ suffix].wav` (or `x[ suffix] (n).wav`)
/// without replacing anything, then remove the part file.
fn publish(part: &Path, suffix: &str) -> io::Result<PathBuf> {
    let name = part
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("recording.wav.part");
    let stem = name.strip_suffix(PART).unwrap_or(name);
    let dir = part.parent().unwrap_or(Path::new("."));
    for n in 1..1000 {
        let target = if n == 1 {
            dir.join(format!("{stem}{suffix}.wav"))
        } else {
            dir.join(format!("{stem}{suffix} ({n}).wav"))
        };
        match std::fs::hard_link(part, &target) {
            Ok(()) => {
                std::fs::remove_file(part)?;
                if let Ok(d) = File::open(dir) {
                    let _ = d.sync_all();
                }
                return Ok(target);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            // FAT, exFAT and some network folders have no hard links: fall
            // back to a rename onto a name checked to be free.
            Err(_) if target.symlink_metadata().is_ok() => continue,
            Err(_) => {
                std::fs::rename(part, &target)?;
                if let Ok(d) = File::open(dir) {
                    let _ = d.sync_all();
                }
                return Ok(target);
            }
        }
    }
    Err(io::Error::other("no free file name"))
}

struct Writer {
    out: BufWriter<File>,
    rate: u32,
    channels: u16,
    data: u64,
    since_update: u64,
}

impl Writer {
    fn new(file: File, rate: u32, channels: u16) -> io::Result<Self> {
        let mut out = BufWriter::with_capacity(1 << 16, file);
        out.write_all(&header(rate, channels, 0))?;
        Ok(Self {
            out,
            rate,
            channels,
            data: 0,
            since_update: 0,
        })
    }
    /// Returns false once the size limit is reached.
    fn write(&mut self, samples: &[f32]) -> io::Result<bool> {
        let align = u64::from(self.channels * BYTES);
        let room = (LIMIT - HEADER - self.data) / align * u64::from(self.channels);
        let take = samples.len().min(room as usize);
        let whole = take - take % usize::from(self.channels);
        for &x in &samples[..whole] {
            self.out.write_all(&sample(x))?;
        }
        let bytes = whole as u64 * u64::from(BYTES);
        self.data += bytes;
        self.since_update += bytes;
        if self.since_update >= u64::from(self.rate) * align {
            self.update()?;
        }
        // A trailing partial frame is dropped; only the limit stops.
        Ok(take == samples.len())
    }
    /// Make the file on disk a valid WAV of everything written so far.
    fn update(&mut self) -> io::Result<()> {
        self.out.flush()?;
        let f = self.out.get_mut();
        f.seek(SeekFrom::Start(0))?;
        f.write_all(&header(self.rate, self.channels, self.data as u32))?;
        f.seek(SeekFrom::End(0))?;
        f.sync_data()?;
        self.since_update = 0;
        Ok(())
    }
}

/// Write everything received on `rx` into the part file, then publish it.
/// Returns `None` when no audio arrived (the empty part file is removed).
pub fn spawn(
    file: File,
    part: PathBuf,
    rx: Receiver<Msg>,
) -> JoinHandle<Result<Option<Saved>, String>> {
    std::thread::Builder::new()
        .name("falcorecorder-wav".into())
        .spawn(move || run(file, &part, rx).map_err(|e| format!("{}: {e}", part.display())))
        .expect("cannot start the WAV writer thread")
}

fn run(file: File, part: &Path, rx: Receiver<Msg>) -> io::Result<Option<Saved>> {
    let mut file = Some(file);
    let mut w: Option<Writer> = None;
    let mut full = false;
    // The sender is dropped when capture stops.
    while let Ok(msg) = rx.recv() {
        match msg {
            Msg::Format { rate, channels } => {
                if let Some(f) = file.take() {
                    w = Some(Writer::new(f, rate, channels.max(1))?);
                } else if w
                    .as_ref()
                    .is_some_and(|w| (w.rate, w.channels) != (rate, channels))
                {
                    // The header cannot describe two formats: keep what
                    // was recorded; capture then stops (writer gone).
                    break;
                }
            }
            Msg::Samples(s) => {
                if let Some(w) = w.as_mut()
                    && !w.write(&s)?
                {
                    full = true;
                    break;
                }
            }
        }
    }
    let Some(mut w) = w.filter(|w| w.data > 0) else {
        drop(file);
        std::fs::remove_file(part)?;
        return Ok(None);
    };
    w.update()?;
    w.out.get_ref().sync_all()?;
    let (rate, channels, data) = (w.rate, w.channels, w.data);
    // Publish while still holding the lock, so another running copy cannot
    // take the file for an interrupted one and "recover" it.
    let path = publish(part, "")?;
    drop(w);
    Ok(Some(Saved {
        path,
        frames: data / u64::from(channels * BYTES),
        rate,
        channels,
        full,
    }))
}

/// Publish part files left by an interrupted session. Files locked by a
/// recording in progress (another instance) are left alone.
pub fn recover(dir: &Path, suffix: &str) -> Vec<Result<PathBuf, String>> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut out = vec![];
    for e in entries.flatten() {
        let path = e.path();
        if !path.to_string_lossy().ends_with(PART) {
            continue;
        }
        match repair(&path) {
            Ok(true) => {
                out.push(publish(&path, suffix).map_err(|e| format!("{}: {e}", path.display())))
            }
            Ok(false) => {}
            Err(e) => out.push(Err(format!("{}: {e}", path.display()))),
        }
    }
    out
}

/// Fix the header of a part file from its length. Returns false when the
/// file is in use, or holds no audio and was removed.
fn repair(path: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    // Only a regular file: never follow a link planted in the folder.
    let before = path.symlink_metadata()?;
    if !before.file_type().is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let mut f = OpenOptions::new().read(true).write(true).open(path)?;
    let after = f.metadata()?;
    if (after.dev(), after.ino()) != (before.dev(), before.ino()) {
        return Err(io::Error::other("file replaced while opening"));
    }
    if f.try_lock().is_err() {
        return Ok(false);
    }
    let len = f.metadata()?.len();
    let mut h = [0u8; HEADER as usize];
    if len <= HEADER || f.read_exact(&mut h).is_err() || &h[0..4] != b"RIFF" || &h[8..12] != b"WAVE"
    {
        if len <= HEADER {
            drop(f);
            std::fs::remove_file(path)?;
            return Ok(false);
        }
        return Err(io::Error::other("not a Falco Recorder WAV part file"));
    }
    let channels = u16::from_le_bytes([h[22], h[23]]).max(1);
    let rate = u32::from_le_bytes([h[24], h[25], h[26], h[27]]);
    if channels > MAX_CHANNELS || !RATES.contains(&rate) {
        return Err(io::Error::other("not a Falco Recorder WAV part file"));
    }
    let align = u64::from(channels) * u64::from(BYTES);
    let data = ((len - HEADER) / align * align).min(LIMIT);
    f.set_len(HEADER + data)?;
    f.seek(SeekFrom::Start(0))?;
    f.write_all(&header(rate, channels, data as u32))?;
    f.sync_all()?;
    Ok(true)
}

/// Sample encodings the reader understands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Encoding {
    I16,
    I24,
    I32,
    F32,
}

impl Encoding {
    fn bytes(self) -> usize {
        match self {
            Encoding::I16 => 2,
            Encoding::I24 => 3,
            Encoding::I32 | Encoding::F32 => 4,
        }
    }
    fn decode(self, b: &[u8]) -> f32 {
        match self {
            Encoding::I16 => f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.,
            Encoding::I24 => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.,
            Encoding::I32 => {
                (f64::from(i32::from_le_bytes([b[0], b[1], b[2], b[3]])) / 2_147_483_648.) as f32
            }
            // Float files may hold values past full scale, infinities or
            // NaN: never send those to the speakers.
            Encoding::F32 => {
                let x = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                if x.is_finite() { x.clamp(-1., 1.) } else { 0. }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub rate: u32,
    pub channels: u16,
    pub encoding: Encoding,
    data: u64,
    pub frames: u64,
}

impl Info {
    fn frame_bytes(&self) -> u64 {
        (self.encoding.bytes() * usize::from(self.channels)) as u64
    }
}

fn unsupported(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

/// Read the RIFF chunks up to `data`. A data size of 0 or past the end of the
/// file (an interrupted recording) is replaced by what the file holds.
pub fn probe(f: &mut File) -> io::Result<Info> {
    let len = f.metadata()?.len();
    f.seek(SeekFrom::Start(0))?;
    let mut riff = [0u8; 12];
    f.read_exact(&mut riff)?;
    if &riff[0..4] != b"RIFF" || &riff[8..12] != b"WAVE" {
        return Err(unsupported("not a WAV file"));
    }
    let mut fmt: Option<(u16, u16, u32, u16)> = None;
    loop {
        let mut head = [0u8; 8];
        f.read_exact(&mut head)
            .map_err(|_| unsupported("no audio data in the WAV file"))?;
        let size = u64::from(u32::from_le_bytes([head[4], head[5], head[6], head[7]]));
        let at = f.stream_position()?;
        match &head[0..4] {
            b"fmt " => {
                let mut b = [0u8; 40];
                let n = size.min(40) as usize;
                f.read_exact(&mut b[..n])?;
                let mut tag = u16::from_le_bytes([b[0], b[1]]);
                if tag == 0xFFFE && n >= 26 {
                    // WAVE_FORMAT_EXTENSIBLE: the real tag opens the sub-format GUID.
                    tag = u16::from_le_bytes([b[24], b[25]]);
                }
                fmt = Some((
                    tag,
                    u16::from_le_bytes([b[2], b[3]]),
                    u32::from_le_bytes([b[4], b[5], b[6], b[7]]),
                    u16::from_le_bytes([b[14], b[15]]),
                ));
            }
            b"data" => {
                let (tag, channels, rate, bits) =
                    fmt.ok_or_else(|| unsupported("WAV without format"))?;
                let encoding = match (tag, bits) {
                    (1, 16) => Encoding::I16,
                    (1, 24) => Encoding::I24,
                    (1, 32) => Encoding::I32,
                    (3, 32) => Encoding::F32,
                    _ => {
                        return Err(unsupported(
                            "WAV encoding not supported (PCM 16/24/32 bit or float 32 bit)",
                        ));
                    }
                };
                if channels == 0 || channels > MAX_CHANNELS || !RATES.contains(&rate) {
                    return Err(unsupported(
                        "WAV format not supported (1–64 channels, 1–768 kHz)",
                    ));
                }
                let room = len.saturating_sub(at);
                let size = if size == 0 || size > room { room } else { size };
                let mut info = Info {
                    rate,
                    channels,
                    encoding,
                    data: at,
                    frames: 0,
                };
                info.frames = size / info.frame_bytes();
                return Ok(info);
            }
            _ => {}
        }
        // Chunks are padded to an even size.
        f.seek(SeekFrom::Start(at + size + (size & 1)))?;
    }
}

/// Sequential reader of interleaved f32 frames, with seeking.
pub struct Reader {
    file: io::BufReader<File>,
    pub info: Info,
    pos: u64,
    raw: Vec<u8>,
}

impl Reader {
    pub fn open(path: &Path) -> io::Result<Self> {
        // Opening a FIFO or device would block or never end.
        if !std::fs::metadata(path)?.is_file() {
            return Err(unsupported("not a regular file"));
        }
        let mut f = File::open(path)?;
        let info = probe(&mut f)?;
        let mut r = Self {
            file: io::BufReader::with_capacity(1 << 16, f),
            info,
            pos: 0,
            raw: vec![],
        };
        r.seek(0)?;
        Ok(r)
    }
    pub fn seek(&mut self, frame: u64) -> io::Result<()> {
        self.pos = frame.min(self.info.frames);
        let at = self.info.data + self.pos * self.info.frame_bytes();
        self.file.seek(SeekFrom::Start(at))?;
        Ok(())
    }
    /// Fill `out` (whole frames) and return the frames read; 0 at the end.
    pub fn read(&mut self, out: &mut [f32]) -> io::Result<usize> {
        let ch = usize::from(self.info.channels);
        let frames = ((out.len() / ch) as u64).min(self.info.frames - self.pos) as usize;
        let bytes = self.info.encoding.bytes();
        self.raw.resize(frames * ch * bytes, 0);
        self.file.read_exact(&mut self.raw)?;
        for (o, b) in out.iter_mut().zip(self.raw.chunks_exact(bytes)) {
            *o = self.info.encoding.decode(b);
        }
        self.pos += frames as u64;
        Ok(frames)
    }
}

/// Peak of all channels for every `per` frames, for the waveform.
pub fn peaks(path: &Path, per_second: u32) -> io::Result<(Info, Vec<f32>)> {
    let mut r = Reader::open(path)?;
    let per = (r.info.rate / per_second).max(1) as usize;
    let ch = usize::from(r.info.channels);
    let mut buf = vec![0f32; per * ch];
    let mut out = Vec::with_capacity((r.info.frames / per as u64 + 1) as usize);
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.push(buf[..n * ch].iter().fold(0f32, |m, x| m.max(x.abs())));
    }
    Ok((r.info, out))
}

/// `path`, or `name (2).wav`, `name (3).wav`… when it exists.
pub fn free_name(path: &Path) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let mut p = path.to_path_buf();
    let mut n = 1;
    while p.symlink_metadata().is_ok() {
        n += 1;
        p.set_file_name(format!("{stem} ({n}).wav"));
    }
    p
}

/// Write `to` through a new temporary file of our own, renamed over `to`
/// when complete: `to` is always either the old file or the whole new one.
pub fn write_atomically(
    to: &Path,
    fill: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let dir = to.parent().unwrap_or(Path::new("."));
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    // Never an existing file (or a link planted there).
    let (mut out, tmp) = (0..100)
        .find_map(|i| {
            let tmp = dir.join(format!(".{name}.saving{i}"));
            match OpenOptions::new().write(true).create_new(true).open(&tmp) {
                Ok(f) => Some(Ok((f, tmp))),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => None,
                Err(e) => Some(Err(e)),
            }
        })
        .unwrap_or_else(|| Err(io::Error::other("cannot create a temporary file")))?;
    let result = (|| {
        fill(&mut out)?;
        out.sync_all()?;
        std::fs::rename(&tmp, to)?;
        if let Ok(d) = File::open(dir) {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Copy `from` to `to` through a temporary file, so `to` is either the old
/// file or the complete new one. Overwriting was confirmed by the dialog.
pub fn copy(from: &Path, to: &Path) -> io::Result<()> {
    if from == to {
        return Ok(());
    }
    write_atomically(to, |out| io::copy(&mut File::open(from)?, out).map(|_| ()))
}

/// The parts of a file kept after cuts, as file frame ranges in order.
/// Cutting never changes the file: the edit is applied when playing and
/// when saving under a new name.
pub type Segments = Vec<(u64, u64)>;

pub fn total(segments: &[(u64, u64)]) -> u64 {
    segments.iter().map(|(a, b)| b - a).sum()
}

/// Remove `from..to` of the edited timeline (frames counted across the
/// kept segments) and return the new segments.
pub fn cut(segments: &[(u64, u64)], from: u64, to: u64) -> Segments {
    let mut out: Segments = vec![];
    let mut push = |a: u64, b: u64| {
        if a < b {
            match out.last_mut() {
                Some(last) if last.1 == a => last.1 = b,
                _ => out.push((a, b)),
            }
        }
    };
    let mut at = 0;
    for &(a, b) in segments {
        let (start, end) = (at, at + (b - a));
        // The part before the cut, then the part after it.
        push(a, a + from.clamp(start, end) - start);
        push(a + to.clamp(start, end) - start, b);
        at = end;
    }
    out
}

/// Reads the kept segments of a file one after the other.
pub struct Edited {
    reader: Reader,
    segments: Segments,
    /// Current segment and frames left in it.
    seg: usize,
    left: u64,
}

impl Edited {
    pub fn open(path: &Path, segments: &[(u64, u64)]) -> io::Result<Self> {
        let reader = Reader::open(path)?;
        let n = reader.info.frames;
        // Segments beyond the file (it changed since) are trimmed.
        let segments = segments
            .iter()
            .map(|&(a, b)| (a.min(n), b.min(n)))
            .filter(|(a, b)| a < b)
            .collect();
        let mut e = Self {
            reader,
            segments,
            seg: 0,
            left: 0,
        };
        e.seek(0)?;
        Ok(e)
    }
    pub fn info(&self) -> &Info {
        &self.reader.info
    }
    pub fn frames(&self) -> u64 {
        total(&self.segments)
    }
    /// Go to a frame of the edited timeline.
    pub fn seek(&mut self, frame: u64) -> io::Result<()> {
        let mut at = 0;
        for (i, &(a, b)) in self.segments.iter().enumerate() {
            if frame < at + (b - a) {
                let off = frame - at;
                self.seg = i;
                self.left = b - a - off;
                return self.reader.seek(a + off);
            }
            at += b - a;
        }
        self.seg = self.segments.len();
        self.left = 0;
        Ok(())
    }
    /// Fill `out` (whole frames) and return the frames read; 0 at the end.
    pub fn read(&mut self, out: &mut [f32]) -> io::Result<usize> {
        let ch = usize::from(self.reader.info.channels);
        let want = out.len() / ch;
        let mut done = 0;
        while done < want {
            if self.left == 0 {
                self.seg += 1;
                let Some(&(a, b)) = self.segments.get(self.seg) else {
                    break;
                };
                self.reader.seek(a)?;
                self.left = b - a;
            }
            let n = (want - done).min(self.left as usize);
            let got = self.reader.read(&mut out[done * ch..(done + n) * ch])?;
            if got == 0 {
                break;
            }
            done += got;
            self.left -= got as u64;
        }
        Ok(done)
    }
}

/// Save the kept segments of `from` as a new WAV `to`, in the same sample
/// format (the audio bytes are copied, not converted).
pub fn export(from: &Path, segments: &[(u64, u64)], to: &Path) -> io::Result<()> {
    if from == to {
        return Err(io::Error::other(
            "choose another name to save the edited recording",
        ));
    }
    let mut src = File::open(from)?;
    let info = probe(&mut src)?;
    let fb = info.frame_bytes();
    let n = info.frames;
    let data: u64 = segments
        .iter()
        .map(|&(a, b)| b.min(n).saturating_sub(a.min(n)) * fb)
        .sum();
    if data > LIMIT - HEADER {
        return Err(io::Error::other(
            "the edited recording is larger than a WAV file allows",
        ));
    }
    write_atomically(to, |out| {
        let mut h = header(info.rate, info.channels, data as u32);
        let bytes = info.encoding.bytes() as u16;
        let align = info.channels * bytes;
        let tag: u16 = if info.encoding == Encoding::F32 { 3 } else { 1 };
        h[20..22].copy_from_slice(&tag.to_le_bytes());
        h[28..32].copy_from_slice(&(info.rate * u32::from(align)).to_le_bytes());
        h[32..34].copy_from_slice(&align.to_le_bytes());
        h[34..36].copy_from_slice(&(bytes * 8).to_le_bytes());
        let mut w = BufWriter::with_capacity(1 << 16, out);
        w.write_all(&h)?;
        for &(a, b) in segments {
            let (a, b) = (a.min(n), b.min(n));
            if a < b {
                src.seek(SeekFrom::Start(info.data + a * fb))?;
                let want = (b - a) * fb;
                if io::copy(&mut (&mut src).take(want), &mut w)? != want {
                    return Err(io::Error::other("the source file is shorter than expected"));
                }
            }
        }
        w.flush()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::sync_channel;

    fn dir(name: &str) -> PathBuf {
        let d = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/target/wav-test")).join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn read_header(p: &Path) -> (u16, u32, u32, u64) {
        let b = std::fs::read(p).unwrap();
        let u32_at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        (
            u16::from_le_bytes([b[22], b[23]]),
            u32_at(24),
            u32_at(40),
            b.len() as u64,
        )
    }

    #[test]
    fn records_and_publishes_without_overwriting() {
        let d = dir("publish");
        std::fs::write(d.join("take.wav"), b"existing").unwrap();
        let (f, part) = create(&d, "take").unwrap();
        assert!(part.ends_with("take (2).wav.part"));
        let (tx, rx) = sync_channel(8);
        let h = spawn(f, part.clone(), rx);
        tx.send(Msg::Format {
            rate: 48000,
            channels: 2,
        })
        .unwrap();
        tx.send(Msg::Samples(vec![0.5, -0.5, 1.5, -2.0])).unwrap();
        drop(tx);
        let saved = h.join().unwrap().unwrap().unwrap();
        assert_eq!(saved.frames, 2);
        assert!(saved.path.ends_with("take (2).wav"));
        assert!(!part.exists());
        assert_eq!(std::fs::read(d.join("take.wav")).unwrap(), b"existing");
        let (ch, rate, data, len) = read_header(&saved.path);
        assert_eq!((ch, rate, data, len), (2, 48000, 12, 56));
        let b = std::fs::read(&saved.path).unwrap();
        // 1.5 clips to full scale, -2.0 to negative full scale.
        assert_eq!(&b[44..47], &sample(0.5));
        assert_eq!(&b[50..53], &[0xff, 0xff, 0x7f]);
        assert_eq!(&b[53..56], &[0x01, 0x00, 0x80]);
    }

    #[test]
    fn nothing_recorded_leaves_nothing() {
        let d = dir("empty");
        let (f, part) = create(&d, "none").unwrap();
        let (tx, rx) = sync_channel(1);
        let h = spawn(f, part.clone(), rx);
        drop(tx);
        assert_eq!(h.join().unwrap().unwrap(), None);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
    }

    #[test]
    fn recovers_an_interrupted_file() {
        let d = dir("recover");
        let (f, _) = create(&d, "crash").unwrap();
        let mut w = Writer::new(f, 44100, 1).unwrap();
        w.write(&[0.25; 1000]).unwrap();
        w.out.flush().unwrap();
        // A crash: header still says 0 bytes, plus half a frame on disk.
        let mut raw = w.out.into_inner().unwrap();
        raw.write_all(&[0x11]).unwrap();
        drop(raw);
        // Locked part files of a live recording are skipped.
        let (busy, busy_part) = create(&d, "busy").unwrap();
        let got = recover(&d, " (recovered)");
        assert_eq!(got.len(), 1);
        let p = got[0].clone().unwrap();
        assert!(p.ends_with("crash (recovered).wav"));
        assert_eq!(read_header(&p), (1, 44100, 3000, 3044));
        assert!(busy_part.exists());
        drop(busy);
        // Once unlocked, an empty part file is simply removed.
        assert!(recover(&d, " (recovered)").is_empty());
        assert!(!busy_part.exists());
    }

    #[test]
    fn stops_at_the_size_limit() {
        let d = dir("limit");
        let (f, _) = create(&d, "big").unwrap();
        let mut w = Writer::new(f, 48000, 2).unwrap();
        w.data = LIMIT - HEADER - 6;
        assert!(!w.write(&[0.; 4]).unwrap());
        assert_eq!(w.data, LIMIT - HEADER);
    }

    #[test]
    fn reads_back_what_it_writes() {
        let d = dir("read");
        let (f, part) = create(&d, "r").unwrap();
        let (tx, rx) = sync_channel(4);
        let h = spawn(f, part, rx);
        tx.send(Msg::Format {
            rate: 1000,
            channels: 2,
        })
        .unwrap();
        let samples: Vec<f32> = (0..400).map(|i| (i as f32 / 400.) - 0.5).collect();
        tx.send(Msg::Samples(samples.clone())).unwrap();
        drop(tx);
        let path = h.join().unwrap().unwrap().unwrap().path;
        let mut r = Reader::open(&path).unwrap();
        assert_eq!(
            (r.info.rate, r.info.channels, r.info.frames),
            (1000, 2, 200)
        );
        let mut buf = vec![0f32; 300];
        assert_eq!(r.read(&mut buf).unwrap(), 150);
        assert!((buf[0] - samples[0]).abs() < 1e-6 && (buf[299] - samples[299]).abs() < 1e-6);
        assert_eq!(r.read(&mut buf).unwrap(), 50);
        assert_eq!(r.read(&mut buf).unwrap(), 0);
        r.seek(190).unwrap();
        assert_eq!(r.read(&mut buf).unwrap(), 10);
        assert!((buf[0] - samples[380]).abs() < 1e-6);
        let (_, p) = peaks(&path, 25).unwrap();
        assert_eq!(p.len(), 5, "40 frames per peak at 25/s");
        assert!((p[4] - 0.4975).abs() < 1e-3);
        // Save as: a complete copy, and the original stays.
        let to = d.join("named.wav");
        copy(&path, &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), std::fs::read(&path).unwrap());
    }

    #[test]
    fn reads_other_encodings_and_chunks() {
        let d = dir("formats");
        // 16-bit stereo with a LIST chunk before data, and float mono.
        let mut b = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        b.extend(16u32.to_le_bytes());
        b.extend([1, 0, 2, 0]);
        b.extend(8000u32.to_le_bytes());
        b.extend(32000u32.to_le_bytes());
        b.extend([4, 0, 16, 0]);
        b.extend(b"LIST");
        b.extend(3u32.to_le_bytes());
        b.extend([1, 2, 3, 0]);
        b.extend(b"data");
        b.extend(4u32.to_le_bytes());
        b.extend(16384i16.to_le_bytes());
        b.extend((-32768i16).to_le_bytes());
        std::fs::write(d.join("a.wav"), &b).unwrap();
        let mut r = Reader::open(&d.join("a.wav")).unwrap();
        let mut buf = [0f32; 2];
        assert_eq!(r.read(&mut buf).unwrap(), 1);
        assert_eq!(buf, [0.5, -1.0]);
        let mut f = header(48000, 1, 0).to_vec();
        f[20] = 3;
        f[34] = 32;
        f.extend(0.25f32.to_le_bytes());
        std::fs::write(d.join("f.wav"), &f).unwrap();
        let r = Reader::open(&d.join("f.wav")).unwrap();
        assert_eq!((r.info.encoding, r.info.frames), (Encoding::F32, 1));
        std::fs::write(d.join("x.wav"), b"RIFF....WAVEjunk").unwrap();
        assert!(Reader::open(&d.join("x.wav")).is_err());
    }

    /// Header of a 1-frame WAV with the given format fields.
    fn wav_with(tag: u16, channels: u16, rate: u32, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        b.extend(16u32.to_le_bytes());
        b.extend(tag.to_le_bytes());
        b.extend(channels.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend(0u16.to_le_bytes());
        b.extend(bits.to_le_bytes());
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        b
    }

    #[test]
    fn rejects_hostile_formats() {
        let d = dir("hostile");
        // Before validation these asked for terabytes of buffer in `peaks`.
        for (ch, rate) in [
            (65535, 4_000_000_000),
            (1, 4_000_000_000),
            (65, 48000),
            (2, 10),
        ] {
            let p = d.join(format!("{ch}-{rate}.wav"));
            std::fs::write(&p, wav_with(1, ch, rate, 16, &[0; 64])).unwrap();
            assert!(Reader::open(&p).is_err(), "{ch} ch {rate} Hz accepted");
            assert!(peaks(&p, 25).is_err());
        }
        // Truncated chunks, a fmt chunk too short, a chunk size past the end.
        for bytes in [
            b"RIFF\0\0\0\0WAVE".to_vec(),
            b"RIFF\0\0\0\0WAVEfmt \x04\0\0\0\x01\0\x01\0data\0\0\0\0".to_vec(),
            b"RIFF\0\0\0\0WAVEjunk\xff\xff\xff\xffdata".to_vec(),
        ] {
            let p = d.join("broken.wav");
            std::fs::write(&p, bytes).unwrap();
            assert!(Reader::open(&p).is_err());
        }
        // A part file claiming 60000 channels: an error, not an overflow.
        let part = d.join(format!("x{PART}"));
        std::fs::write(&part, wav_with(1, 60000, 48000, 24, &[0; 600])).unwrap();
        assert!(repair(&part).is_err());
    }

    #[test]
    fn float_samples_are_made_safe() {
        let d = dir("float");
        let data: Vec<u8> = [2.0f32, f32::INFINITY, f32::NAN, -0.5]
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect();
        let p = d.join("f.wav");
        std::fs::write(&p, wav_with(3, 1, 48000, 32, &data)).unwrap();
        let mut r = Reader::open(&p).unwrap();
        let mut buf = [9f32; 4];
        assert_eq!(r.read(&mut buf).unwrap(), 4);
        assert_eq!(buf, [1.0, 0.0, 0.0, -0.5]);
    }

    #[test]
    fn save_as_never_touches_other_files() {
        let d = dir("saveas");
        let from = d.join("take.wav");
        std::fs::write(&from, b"new").unwrap();
        let to = d.join("named.wav");
        std::fs::write(&to, b"old").unwrap();
        // Someone else's file where the temporary file would go.
        let other = d.join(".named.wav.saving0");
        std::fs::write(&other, b"not ours").unwrap();
        copy(&from, &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"new");
        assert_eq!(std::fs::read(&other).unwrap(), b"not ours");
        assert!(
            !d.join(".named.wav.saving1").exists(),
            "temporary file left"
        );
        // A missing source leaves the destination as it was.
        assert!(copy(&d.join("missing.wav"), &to).is_err());
        assert_eq!(std::fs::read(&to).unwrap(), b"new");
        // ".wav" added to a typed name never replaces an existing file.
        assert_eq!(free_name(&d.join("fresh.wav")), d.join("fresh.wav"));
        assert_eq!(free_name(&to), d.join("named (2).wav"));
    }

    /// Mutated and truncated files must give an error or valid audio, never
    /// a panic, a huge allocation or an endless loop.
    #[test]
    fn survives_damaged_files() {
        let d = dir("fuzz");
        let mut seeds = vec![
            wav_with(1, 2, 48000, 16, &[1; 64]),
            wav_with(1, 1, 44100, 24, &[2; 60]),
            wav_with(3, 2, 96000, 32, &[3; 64]),
        ];
        let mut ext = wav_with(1, 2, 48000, 24, &[4; 60]);
        ext[20] = 0xFE;
        ext[21] = 0xFF;
        seeds.push(ext);
        let mut x: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let p = d.join("f.wav");
        for i in 0..20_000 {
            let mut b = seeds[i % seeds.len()].clone();
            for _ in 0..1 + next() % 6 {
                let at = (next() as usize) % b.len();
                b[at] = next() as u8;
            }
            if next() % 4 == 0 {
                let keep = (next() as usize) % b.len();
                b.truncate(keep);
            }
            std::fs::write(&p, &b).unwrap();
            if let Ok(mut r) = Reader::open(&p) {
                assert!((1..=MAX_CHANNELS).contains(&r.info.channels));
                assert!(r.info.frames * r.info.frame_bytes() <= b.len() as u64);
                let mut buf = vec![0f32; 256 * usize::from(r.info.channels)];
                while r.read(&mut buf).unwrap() > 0 {}
                assert!(buf.iter().all(|v| v.is_finite() && v.abs() <= 1.));
                let _ = r.seek(next());
                let _ = peaks(&p, 25).unwrap();
            }
        }
    }

    #[test]
    fn partial_frames_and_format_changes() {
        let d = dir("partial");
        let (f, part) = create(&d, "p").unwrap();
        let (tx, rx) = sync_channel(8);
        let h = spawn(f, part, rx);
        tx.send(Msg::Format {
            rate: 48000,
            channels: 2,
        })
        .unwrap();
        // Three samples: a trailing half frame must not count as "full".
        tx.send(Msg::Samples(vec![0.1, 0.2, 0.3])).unwrap();
        tx.send(Msg::Samples(vec![0.1, 0.2])).unwrap();
        // A different format ends the file with what came before it.
        tx.send(Msg::Format {
            rate: 44100,
            channels: 2,
        })
        .unwrap();
        let _ = tx.send(Msg::Samples(vec![0.5; 2]));
        drop(tx);
        let saved = h.join().unwrap().unwrap().unwrap();
        assert_eq!((saved.frames, saved.rate, saved.full), (2, 48000, false));
    }

    #[test]
    fn recovery_refuses_links_and_bad_rates() {
        let d = dir("links");
        let victim = d.join("victim.wav");
        let mut v = header(48000, 2, 0).to_vec();
        v.extend([7u8; 600]);
        std::fs::write(&victim, &v).unwrap();
        std::os::unix::fs::symlink(&victim, d.join(format!("evil{PART}"))).unwrap();
        let mut bad = header(u32::MAX, 2, 0).to_vec();
        bad.extend([0u8; 600]);
        std::fs::write(d.join(format!("rate{PART}")), &bad).unwrap();
        let out = recover(&d, " (recovered)");
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(Result::is_err), "{out:?}");
        assert_eq!(std::fs::read(&victim).unwrap(), v, "link target changed");
    }

    #[test]
    fn open_refuses_special_files() {
        assert!(Reader::open(Path::new("/dev/zero")).is_err());
        assert!(Reader::open(Path::new("/")).is_err());
    }

    #[test]
    fn cuts_segments() {
        let s = vec![(0, 100)];
        assert_eq!(cut(&s, 10, 20), vec![(0, 10), (20, 100)]);
        let s = cut(&s, 10, 20);
        // Across the join: edited 5..15 is file 5..10 and 20..25.
        assert_eq!(cut(&s, 5, 15), vec![(0, 5), (25, 100)]);
        assert_eq!(cut(&s, 0, 90), Vec::<(u64, u64)>::new());
        assert_eq!(cut(&s, 0, 0), s);
        assert_eq!(cut(&s, 85, 200), vec![(0, 10), (20, 95)]);
        assert_eq!(total(&cut(&s, 3, 50)), 90 - 47);
    }

    #[test]
    fn plays_and_saves_only_what_is_kept() {
        let d = dir("edit");
        let (f, part) = create(&d, "e").unwrap();
        let (tx, rx) = sync_channel(4);
        let h = spawn(f, part, rx);
        tx.send(Msg::Format {
            rate: 1000,
            channels: 1,
        })
        .unwrap();
        // Sample i has value i / 1000.
        tx.send(Msg::Samples((0..1000).map(|i| i as f32 / 1000.).collect()))
            .unwrap();
        drop(tx);
        let path = h.join().unwrap().unwrap().unwrap().path;
        let segs = cut(&cut(&[(0, 1000)], 100, 300), 500, 600);
        // The second cut is in edited frames: file 700..800.
        assert_eq!(segs, vec![(0, 100), (300, 700), (800, 1000)]);
        let mut e = Edited::open(&path, &segs).unwrap();
        assert_eq!(e.frames(), 700);
        let mut buf = vec![0f32; 1000];
        assert_eq!(e.read(&mut buf).unwrap(), 700);
        let at = |b: &[f32], i: usize| (b[i] * 1000.).round() as u32;
        assert_eq!(
            (at(&buf, 99), at(&buf, 100), at(&buf, 499), at(&buf, 500)),
            (99, 300, 699, 800)
        );
        e.seek(250).unwrap();
        assert_eq!(e.read(&mut buf[..10]).unwrap(), 10);
        assert_eq!(at(&buf, 0), 450);
        e.seek(9999).unwrap();
        assert_eq!(e.read(&mut buf).unwrap(), 0);
        // Saving writes exactly the kept audio; the recording stays whole.
        let to = d.join("edited.wav");
        export(&path, &segs, &to).unwrap();
        let mut r = Reader::open(&to).unwrap();
        assert_eq!(
            (r.info.frames, r.info.rate, r.info.channels),
            (700, 1000, 1)
        );
        let mut all = vec![0f32; 700];
        r.read(&mut all).unwrap();
        let mut e = Edited::open(&path, &segs).unwrap();
        e.read(&mut buf).unwrap();
        assert_eq!(&all[..], &buf[..700]);
        assert_eq!(Reader::open(&path).unwrap().info.frames, 1000);
        assert!(
            export(&path, &segs, &path).is_err(),
            "never over the source"
        );
        // Everything cut: a valid empty WAV.
        export(&path, &[], &d.join("none.wav")).unwrap();
        assert_eq!(Reader::open(&d.join("none.wav")).unwrap().info.frames, 0);
    }
}
