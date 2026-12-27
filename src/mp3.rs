//! Saving as MP3 with LAME (built into the program from the `mp3lame-sys`
//! sources, LGPL). Variable bit rate, quality V2 (about 190 kbit/s), with
//! the LAME/Xing header so players show the right length and can seek.
//! MP3 holds one or two channels: a recording with more is mixed down,
//! odd channels to the left, even channels to the right.
use crate::wav;
use mp3lame_sys as lame;
use std::{
    fs::File,
    io::{self, Seek, SeekFrom, Write},
    path::Path,
};

/// Frames read and encoded at a time.
const BLOCK: usize = 8192;

/// Owns a LAME encoder and releases it on every path.
struct Encoder(*mut lame::lame_global_flags);

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: created by lame_init, closed once here.
        unsafe { lame::lame_close(self.0) };
    }
}

impl Encoder {
    fn new(rate: u32, channels: u16) -> io::Result<Self> {
        // SAFETY: plain calls on the handle LAME returned, checked for null.
        unsafe {
            let g = lame::lame_init();
            if g.is_null() {
                return Err(io::Error::other("cannot start the MP3 encoder"));
            }
            let e = Encoder(g);
            lame::lame_set_in_samplerate(g, rate as i32);
            lame::lame_set_num_channels(g, i32::from(channels));
            lame::lame_set_mode(
                g,
                if channels == 1 {
                    lame::MPEG_mode::MONO
                } else {
                    lame::MPEG_mode::JOINT_STEREO
                },
            );
            lame::lame_set_VBR(g, lame::vbr_mode::vbr_default);
            lame::lame_set_VBR_quality(g, 2.);
            lame::lame_set_quality(g, 2);
            lame::lame_set_bWriteVbrTag(g, 1);
            lame::lame_set_write_id3tag_automatic(g, 0);
            if lame::lame_init_params(g) < 0 {
                return Err(io::Error::other(format!(
                    "MP3 cannot hold audio at {rate} Hz"
                )));
            }
            Ok(e)
        }
    }

    /// Encode `n` frames of the left and right buffers into `out`.
    fn encode(&mut self, l: &[f32], r: &[f32], out: &mut Vec<u8>) -> io::Result<()> {
        let n = l.len().min(r.len());
        out.resize(n * 5 / 4 + 7200, 0);
        // SAFETY: l and r hold n samples; out is sized as LAME documents
        // (1.25 * samples + 7200).
        let got = unsafe {
            lame::lame_encode_buffer_ieee_float(
                self.0,
                l.as_ptr(),
                r.as_ptr(),
                n as i32,
                out.as_mut_ptr(),
                out.len() as i32,
            )
        };
        self.took(got, out)
    }

    fn flush(&mut self, out: &mut Vec<u8>) -> io::Result<()> {
        out.resize(7200, 0);
        // SAFETY: out holds 7200 bytes, the most a flush writes.
        let got = unsafe { lame::lame_encode_flush(self.0, out.as_mut_ptr(), out.len() as i32) };
        self.took(got, out)
    }

    fn took(&self, got: i32, out: &mut Vec<u8>) -> io::Result<()> {
        if got < 0 {
            return Err(io::Error::other(format!("MP3 encoder error {got}")));
        }
        out.truncate(got as usize);
        Ok(())
    }

    /// The LAME/Xing frame with length and seek table, for the file start.
    fn tag(&self) -> Vec<u8> {
        let mut b = vec![0u8; 2880];
        // SAFETY: b holds b.len() bytes; LAME returns how many it wrote,
        // or a larger number when b is too small (then nothing is used).
        let n = unsafe { lame::lame_get_lametag_frame(self.0, b.as_mut_ptr(), b.len()) };
        b.truncate(if n <= b.len() { n } else { 0 });
        b
    }
}

/// Write the kept `segments` of the WAV `from` as an MP3 file `to`.
pub fn export(from: &Path, segments: &[(u64, u64)], to: &Path) -> io::Result<()> {
    let mut src = wav::Edited::open(from, segments)?;
    let (rate, ch) = (src.info().rate, usize::from(src.info().channels));
    let outs: u16 = if ch == 1 { 1 } else { 2 };
    let mut enc = Encoder::new(rate, outs)?;
    wav::write_atomically(to, |file: &mut File| {
        let mut w = io::BufWriter::with_capacity(1 << 16, &mut *file);
        let mut pcm = vec![0f32; BLOCK * ch];
        let (mut l, mut r) = (Vec::with_capacity(BLOCK), Vec::with_capacity(BLOCK));
        let mut mp3 = vec![];
        // Channels mixed into each side, for the average.
        let (nl, nr) = (ch.div_ceil(2), (ch / 2).max(1));
        loop {
            let frames = src.read(&mut pcm)?;
            if frames == 0 {
                break;
            }
            l.clear();
            r.clear();
            for f in pcm[..frames * ch].chunks_exact(ch) {
                if ch <= 2 {
                    l.push(f[0]);
                    r.push(f[ch - 1]);
                } else {
                    let (mut a, mut b) = (0., 0.);
                    for (i, x) in f.iter().enumerate() {
                        if i % 2 == 0 { a += x } else { b += x }
                    }
                    l.push(a / nl as f32);
                    r.push(b / nr as f32);
                }
            }
            enc.encode(&l, &r, &mut mp3)?;
            w.write_all(&mp3)?;
        }
        enc.flush(&mut mp3)?;
        w.write_all(&mp3)?;
        w.flush()?;
        drop(w);
        // The first frame was kept free for the length and seek table.
        let tag = enc.tag();
        if !tag.is_empty() {
            file.seek(SeekFrom::Start(0))?;
            file.write_all(&tag)?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, atomic::AtomicBool};

    /// A WAV of `secs` seconds: a 440 Hz tone at half scale on channel 1,
    /// silence on the others.
    fn tone(path: &Path, rate: u32, channels: u16, secs: u32) {
        let n = rate * secs;
        let mut b = wav::float_header(rate, channels, n * u32::from(channels) * 4).to_vec();
        for i in 0..n {
            let v = 0.5 * (i as f32 * 440. * std::f32::consts::TAU / rate as f32).sin();
            b.extend(v.to_le_bytes());
            for _ in 1..channels {
                b.extend(0f32.to_le_bytes());
            }
        }
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn saves_mp3_that_decodes_back() {
        let d = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/target/mp3-test"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        for (rate, channels, keep, want_ch) in [
            // Stereo, 3 s kept of 4 (a cut in the middle).
            (44100, 2u16, vec![(0, 44100), (88200, 176400)], 2u16),
            (48000, 1, vec![(0, 192000)], 1),
            // Four channels mix down to stereo; 96 kHz is resampled.
            (96000, 4, vec![(0, 384000)], 2),
        ] {
            let src = d.join(format!("in-{rate}-{channels}.wav"));
            tone(&src, rate, channels, 4);
            let out = d.join(format!("out-{rate}-{channels}.mp3"));
            export(&src, &keep, &out).unwrap();
            let size = std::fs::metadata(&out).unwrap().len();
            let back = crate::decode::to_wav(&out, &d.join("back"), &cancel).unwrap();
            let (info, peaks) = wav::peaks(&back, 25).unwrap();
            let secs = info.frames as f64 / f64::from(info.rate);
            let want = wav::total(&keep) as f64 / f64::from(rate);
            println!(
                "{rate} Hz {channels} ch → {} Hz {} ch, {secs:.3} s (want {want}), {size} bytes",
                info.rate, info.channels
            );
            assert_eq!(info.channels, want_ch);
            assert!((secs - want).abs() < 0.06, "{secs} s");
            let loud = peaks.iter().filter(|&&p| p > 0.1).count();
            assert!(
                loud as f64 > peaks.len() as f64 * 0.9,
                "tone lost: {peaks:?}"
            );
            assert!(size < (want * 40_000.) as u64, "not compressed: {size}");
        }
        // Unusual rates are resampled by LAME too.
        let src = d.join("slow.wav");
        tone(&src, 1000, 1, 1);
        export(&src, &[(0, 1000)], &d.join("slow.mp3")).unwrap();
        // A source that is not a WAV: an error and nothing written.
        let bad = d.join("bad.wav");
        std::fs::write(&bad, b"not a wav").unwrap();
        let out = d.join("bad.mp3");
        assert!(export(&bad, &[(0, 10)], &out).is_err());
        assert!(!out.exists());
        assert_eq!(
            std::fs::read_dir(&d)
                .unwrap()
                .filter(|e| e
                    .as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains(".saving"))
                .count(),
            0,
            "no temporary files left"
        );
    }
}
