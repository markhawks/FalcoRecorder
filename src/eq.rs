//! Tone controls: bass, middle and treble, one set for recording and one
//! for playback.
//!
//! Three biquad filters in a row (RBJ Audio EQ Cookbook): a low shelf at
//! 100 Hz, a peak at 1 kHz and a high shelf at 8 kHz, each from −12 to
//! +12 dB. The settings are shared with the PipeWire thread through
//! atomics; the filters recompute their coefficients when they change.
//! With every band at 0 dB, or bypassed, the audio passes untouched.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

/// Range of each band, in dB.
pub const RANGE: f64 = 12.;
/// Bands: centre frequency in Hz and names.
pub const BANDS: [(f64, (&str, &str)); 3] = [
    (100., ("BASS", "BASSI")),
    (1000., ("MID", "MEDI")),
    (8000., ("TREBLE", "ALTI")),
];

/// Settings of one set of tone controls, changed from the GTK side.
pub struct Tone {
    db: [AtomicU32; 3],
    bypass: AtomicBool,
    /// Bumped at every change, so the filters know to recompute.
    version: AtomicU32,
}

impl Tone {
    pub fn new(db: [f64; 3], bypass: bool) -> Arc<Self> {
        let t = Arc::new(Self {
            db: Default::default(),
            bypass: AtomicBool::new(bypass),
            version: AtomicU32::new(0),
        });
        for (i, d) in db.into_iter().enumerate() {
            t.set(i, d);
        }
        t
    }
    pub fn set(&self, band: usize, db: f64) {
        let db = db.clamp(-RANGE, RANGE) as f32;
        self.db[band].store(db.to_bits(), Relaxed);
        self.version.fetch_add(1, Relaxed);
    }
    pub fn get(&self, band: usize) -> f64 {
        f64::from(f32::from_bits(self.db[band].load(Relaxed)))
    }
    pub fn set_bypass(&self, on: bool) {
        self.bypass.store(on, Relaxed);
        self.version.fetch_add(1, Relaxed);
    }
    pub fn bypassed(&self) -> bool {
        self.bypass.load(Relaxed)
    }
    /// The controls change the sound.
    pub fn active(&self) -> bool {
        !self.bypassed() && (0..3).any(|b| self.get(b) != 0.)
    }
}

#[derive(Clone, Copy, Default)]
struct Coef {
    b: [f32; 3],
    a: [f32; 2],
}

/// Coefficients of band `i` at `db` for a sample rate.
fn coef(i: usize, db: f64, rate: f64) -> Coef {
    let f = BANDS[i].0.min(rate * 0.45);
    let a = 10f64.powf(db / 40.);
    let w = std::f64::consts::TAU * f / rate;
    let (sin, cos) = w.sin_cos();
    let (b, a0, a1, a2) = match i {
        // Peak, Q 0.7: wide enough to sound like a tone control.
        1 => {
            let alpha = sin / (2. * 0.7);
            (
                [1. + alpha * a, -2. * cos, 1. - alpha * a],
                1. + alpha / a,
                -2. * cos,
                1. - alpha / a,
            )
        }
        // Shelves, slope 1.
        _ => {
            let alpha = sin / 2. * 2f64.sqrt();
            let k = 2. * a.sqrt() * alpha;
            let s = if i == 0 { -1. } else { 1. };
            (
                [
                    a * ((a + 1.) + s * (a - 1.) * cos + k),
                    -2. * s * a * ((a - 1.) + s * (a + 1.) * cos),
                    a * ((a + 1.) + s * (a - 1.) * cos - k),
                ],
                (a + 1.) - s * (a - 1.) * cos + k,
                2. * s * ((a - 1.) - s * (a + 1.) * cos),
                (a + 1.) - s * (a - 1.) * cos - k,
            )
        }
    };
    Coef {
        b: b.map(|x| (x / a0) as f32),
        a: [(a1 / a0) as f32, (a2 / a0) as f32],
    }
}

/// The filters of one stream: one state per channel and band.
pub struct Eq {
    tone: Arc<Tone>,
    rate: f64,
    seen: u32,
    on: bool,
    coef: [Coef; 3],
    /// Per channel, per band: the two state values (transposed form II).
    state: Vec<[[f32; 2]; 3]>,
}

impl Eq {
    pub fn new(tone: Arc<Tone>, rate: u32) -> Self {
        let mut e = Self {
            tone,
            rate: f64::from(rate.max(1)),
            seen: u32::MAX,
            on: false,
            coef: [Coef::default(); 3],
            state: vec![],
        };
        e.refresh();
        e
    }
    fn refresh(&mut self) {
        let v = self.tone.version.load(Relaxed);
        if v == self.seen {
            return;
        }
        self.seen = v;
        let was = self.on;
        self.on = self.tone.active();
        for (i, c) in self.coef.iter_mut().enumerate() {
            *c = coef(i, self.tone.get(i), self.rate);
        }
        if !was {
            // Starting again from silence avoids a click from old state.
            self.state.iter_mut().for_each(|s| *s = Default::default());
        }
    }
    /// Filter interleaved samples with `ch` channels, in place.
    pub fn run(&mut self, buf: &mut [f32], ch: usize) {
        self.refresh();
        if !self.on || ch == 0 {
            return;
        }
        if self.state.len() != ch {
            self.state = vec![Default::default(); ch];
        }
        for frame in buf.chunks_exact_mut(ch) {
            for (x, st) in frame.iter_mut().zip(&mut self.state) {
                let mut v = *x;
                for (c, s) in self.coef.iter().zip(st.iter_mut()) {
                    let y = c.b[0] * v + s[0];
                    s[0] = c.b[1] * v - c.a[0] * y + s[1];
                    s[1] = c.b[2] * v - c.a[1] * y;
                    v = y;
                }
                // Denormals would slow the PipeWire thread down.
                *x = if v.abs() < 1e-20 { 0. } else { v };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Steady-state gain, in dB, of a sine at `freq` through the filters.
    fn gain_at(tone: &Arc<Tone>, freq: f64) -> f64 {
        let rate = 48000.;
        let mut eq = Eq::new(tone.clone(), rate as u32);
        let n = 48000;
        let mut buf: Vec<f32> = (0..n)
            .map(|i| (std::f64::consts::TAU * freq * i as f64 / rate).sin() as f32 * 0.25)
            .collect();
        eq.run(&mut buf, 1);
        let tail = &buf[n / 2..];
        let peak = tail.iter().fold(0f32, |m, x| m.max(x.abs()));
        20. * (f64::from(peak) / 0.25).log10()
    }

    #[test]
    fn flat_and_bypassed_leave_the_audio_alone() {
        let flat = Tone::new([0.; 3], false);
        let mut eq = Eq::new(flat, 48000);
        let orig: Vec<f32> = (0..256).map(|i| (i as f32 * 0.1).sin()).collect();
        let mut buf = orig.clone();
        eq.run(&mut buf, 2);
        assert_eq!(buf, orig, "bit for bit");
        let by = Tone::new([12., -12., 6.], true);
        let mut eq = Eq::new(by.clone(), 48000);
        eq.run(&mut buf, 2);
        assert_eq!(buf, orig);
        assert!(!by.active());
    }

    #[test]
    fn each_band_moves_its_own_range() {
        let t = Tone::new([12., 0., 0.], false);
        assert!((gain_at(&t, 30.) - 12.).abs() < 1., "bass boost low");
        assert!(gain_at(&t, 5000.).abs() < 0.5, "bass leaves highs");
        let t = Tone::new([0., -12., 0.], false);
        assert!((gain_at(&t, 1000.) + 12.).abs() < 0.5, "mid cut at 1 kHz");
        assert!(gain_at(&t, 40.).abs() < 1., "mid leaves lows");
        let t = Tone::new([0., 0., 12.], false);
        assert!((gain_at(&t, 18000.) - 12.).abs() < 1., "treble boost high");
        assert!(gain_at(&t, 200.).abs() < 0.5, "treble leaves lows");
    }

    #[test]
    fn changes_apply_while_running_and_clamp() {
        let t = Tone::new([0.; 3], false);
        t.set(0, 40.);
        assert_eq!(t.get(0), RANGE);
        t.set(0, 0.);
        let mut eq = Eq::new(t.clone(), 44100);
        let mut buf = vec![0.5f32; 64];
        eq.run(&mut buf, 1);
        assert!(buf.iter().all(|&x| x == 0.5));
        t.set(0, -12.);
        eq.run(&mut buf, 1);
        assert!(buf.iter().any(|&x| x != 0.5), "new setting picked up");
        // Low rates keep the treble band below Nyquist and stable.
        let t = Tone::new([12., 12., 12.], false);
        let mut eq = Eq::new(t, 8000);
        let mut buf: Vec<f32> = (0..8000).map(|i| ((i % 7) as f32 - 3.) * 0.05).collect();
        eq.run(&mut buf, 1);
        assert!(buf.iter().all(|x| x.is_finite() && x.abs() < 10.));
    }
}
