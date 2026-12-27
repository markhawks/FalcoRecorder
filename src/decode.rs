//! Opening audio files other than WAV (MP3, FLAC, Ogg Vorbis, AAC/M4A,
//! ALAC, AIFF, MKV/WebM audio): Symphonia decodes them into a temporary
//! 32-bit float WAV in the cache folder. Playback, waveform, cuts and
//! "Save as" then work on that WAV; the opened file is never changed.
//! Playback itself stays on PipeWire: this is only a file decoder.
use crate::wav;
use std::{
    fs::{File, OpenOptions},
    io::{self, BufWriter, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use symphonia::core::{
    codecs::{CodecParameters, audio::AudioDecoderOptions},
    errors::Error,
    formats::{FormatOptions, TrackType, probe::Hint},
    io::{MediaSourceStream, MediaSourceStreamOptions},
    meta::MetadataOptions,
};

/// Extensions offered by the Open dialog besides WAV.
pub const EXTENSIONS: [&str; 13] = [
    "mp3", "flac", "ogg", "oga", "m4a", "mp4", "aac", "alac", "aif", "aiff", "mka", "webm", "wave",
];

/// Folder of the temporary WAV files.
pub fn cache_dir() -> PathBuf {
    gtk4::glib::user_cache_dir().join("falcorecorder/decoded")
}

/// Remove decoded files left by a previous run (only our own folder).
pub fn clear_cache(dir: &Path) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "wav") && e.file_type().is_ok_and(|t| t.is_file())
            {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

fn bad(what: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.into())
}

fn err(e: Error) -> io::Error {
    match e {
        Error::IoError(e) => e,
        Error::Unsupported(_) => bad("audio format not supported"),
        e => bad(e.to_string()),
    }
}

/// Decode `src` into a new WAV in `dir`. Stops (and removes the partial
/// file) when `cancel` is set.
pub fn to_wav(src: &Path, dir: &Path, cancel: &Arc<AtomicBool>) -> io::Result<PathBuf> {
    if !std::fs::metadata(src)?.is_file() {
        return Err(bad("not a regular file"));
    }
    let file = File::open(src)?;
    let mss = MediaSourceStream::new(Box::new(file), MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    if let Some(ext) = src.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(err)?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| bad("no audio track in the file"))?;
    let id = track.id;
    let Some(CodecParameters::Audio(params)) = &track.codec_params else {
        return Err(bad("no audio track in the file"));
    };
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(params, &AudioDecoderOptions::default())
        .map_err(err)?;

    std::fs::create_dir_all(dir)?;
    let stem = src.file_stem().unwrap_or_default().to_string_lossy();
    let (out_file, out) = (0..1000)
        .find_map(|n| {
            let p = dir.join(format!("{stem} {n}.wav"));
            match OpenOptions::new().write(true).create_new(true).open(&p) {
                Ok(f) => Some(Ok((f, p))),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => None,
                Err(e) => Some(Err(e)),
            }
        })
        .unwrap_or_else(|| Err(io::Error::other("no free file name")))?;
    let result = (|| {
        let mut w = BufWriter::with_capacity(1 << 16, out_file);
        w.write_all(&wav::float_header(0, 0, 0))?;
        let mut spec: Option<(u32, u16)> = None;
        let mut data: u64 = 0;
        let mut samples: Vec<f32> = vec![];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
            }
            let packet = match format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => break,
                // A file cut short ends where it ends.
                Err(Error::IoError(e)) if e.kind() == io::ErrorKind::UnexpectedEof => break,
                Err(e) => return Err(err(e)),
            };
            if packet.track_id != id {
                continue;
            }
            let buf = match decoder.decode(&packet) {
                Ok(b) => b,
                // A damaged packet is skipped, as players do.
                Err(Error::DecodeError(_)) => continue,
                Err(e) => return Err(err(e)),
            };
            let s = buf.spec();
            let this = (s.rate(), s.channels().count() as u16);
            match spec {
                None => {
                    if this.1 == 0
                        || this.1 > wav::MAX_CHANNELS
                        || !(1000..=768_000).contains(&this.0)
                    {
                        return Err(bad("audio format not supported (1–64 channels, 1–768 kHz)"));
                    }
                    spec = Some(this);
                }
                Some(first) if first != this => {
                    return Err(bad("the audio format changes inside the file"));
                }
                _ => {}
            }
            buf.copy_to_vec_interleaved::<f32>(&mut samples);
            data += samples.len() as u64 * 4;
            if data > wav::MAX_DATA {
                return Err(bad("the file is too long for a WAV (4 GB)"));
            }
            for x in &samples {
                let x = if x.is_finite() { x.clamp(-1., 1.) } else { 0. };
                w.write_all(&x.to_le_bytes())?;
            }
        }
        let (rate, channels) = spec.ok_or_else(|| bad("no audio in the file"))?;
        let mut f = w.into_inner().map_err(|e| e.into_error())?;
        f.seek(SeekFrom::Start(0))?;
        f.write_all(&wav::float_header(rate, channels, data as u32))?;
        f.sync_all()
    })();
    match result {
        Ok(()) => Ok(out),
        Err(e) => {
            let _ = std::fs::remove_file(&out);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d =
            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/target/decode-test")).join(name);
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Compressed samples are made with `ffmpeg` when it is installed;
    /// formats it cannot make are skipped (and reported).
    fn encode(tool: &str, args: &[&str]) -> bool {
        std::process::Command::new(tool)
            .args(args)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    #[test]
    fn decodes_compressed_files() {
        let d = dir("ok");
        // Source: a 1 s 16-bit stereo WAV, 440 Hz at half scale.
        let wav_path = d.join("tone.wav");
        let mut b = b"RIFF".to_vec();
        b.extend((36 + 44100u32 * 4).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend([1, 0, 2, 0]);
        b.extend(44100u32.to_le_bytes());
        b.extend((44100u32 * 4).to_le_bytes());
        b.extend([4, 0, 16, 0]);
        b.extend(b"data");
        b.extend((44100u32 * 4).to_le_bytes());
        for i in 0..44100 {
            let v = (16384. * (i as f32 * 440. * std::f32::consts::TAU / 44100.).sin()) as i16;
            b.extend(v.to_le_bytes());
            b.extend(v.to_le_bytes());
        }
        std::fs::write(&wav_path, &b).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let cache = d.join("cache");
        let mut tried = 0;
        for (ext, codec) in [
            ("flac", "flac"),
            ("ogg", "libvorbis"),
            ("mp3", "libmp3lame"),
            ("m4a", "aac"),
            ("aiff", "pcm_s16be"),
        ] {
            let out = d.join(format!("tone.{ext}"));
            let (o, w) = (out.to_str().unwrap(), wav_path.to_str().unwrap());
            if !encode(
                "ffmpeg",
                &["-y", "-loglevel", "quiet", "-i", w, "-c:a", codec, o],
            ) {
                println!("ffmpeg cannot make {ext}: not tested");
                continue;
            }
            tried += 1;
            let decoded = to_wav(&out, &cache, &cancel).unwrap();
            let (info, peaks) = wav::peaks(&decoded, 25).unwrap();
            println!(
                "{ext}: {} Hz, {} ch, {} frames",
                info.rate, info.channels, info.frames
            );
            assert_eq!((info.rate, info.channels), (44100, 2));
            // Encoders may add priming or padding frames.
            assert!(info.frames.abs_diff(44100) < 4000, "{} frames", info.frames);
            let loud = peaks.iter().filter(|&&p| (0.4..0.6).contains(&p)).count();
            assert!(loud >= 20, "{ext}: tone not decoded, peaks {peaks:?}");
            assert!(out.exists(), "the source stays");
        }
        println!("compressed formats tested: {tried}");
        // A WAV decodes too (used for WAV variants our reader refuses).
        let decoded = to_wav(&wav_path, &cache, &cancel).unwrap();
        assert_eq!(wav::Reader::open(&decoded).unwrap().info.frames, 44100);
        // Cancelled: an error and no file left behind.
        let before = std::fs::read_dir(&cache).unwrap().count();
        cancel.store(true, Ordering::Relaxed);
        assert!(to_wav(&wav_path, &cache, &cancel).is_err());
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), before);
        clear_cache(&cache);
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 0);
    }

    #[test]
    fn refuses_what_is_not_audio() {
        let d = dir("bad");
        let cancel = Arc::new(AtomicBool::new(false));
        for (name, bytes) in [
            ("text.mp3", b"hello, not audio".to_vec()),
            ("empty.flac", vec![]),
            (
                "noise.ogg",
                (0..5000u32).map(|i| (i * 7919 % 251) as u8).collect(),
            ),
        ] {
            let p = d.join(name);
            std::fs::write(&p, bytes).unwrap();
            assert!(to_wav(&p, &d.join("cache"), &cancel).is_err(), "{name}");
        }
        assert!(to_wav(Path::new("/dev/zero"), &d, &cancel).is_err());
        let left = std::fs::read_dir(d.join("cache")).map_or(0, |r| r.count());
        assert_eq!(left, 0, "no partial files");
    }
}
