//! Take model shown on screen: peaks, cursor, view, selection and edits.
//!
//! In `--demo` the peaks are synthetic levels produced by a timer. In live
//! mode they come from the PipeWire capture (`push`), while the audio itself
//! goes to the WAV file, and playback positions come from PipeWire too.
//! Editing of real takes does not exist yet.
use std::ops::Range;

/// Simulated level frames per second (one per 40 ms UI tick).
pub const RATE: usize = 25;
/// Narrowest visible span: two seconds.
const MIN_SPAN: usize = 2 * RATE;
/// Span shown at zoom 1 for very short takes, so bars do not get huge.
const MIN_FULL_SPAN: usize = 10 * RATE;
/// Rewind and fast forward speed, in frames per tick (8×).
const WIND: usize = 8;
/// Level decay for the simulated peak hold, per tick.
const HOLD_TICKS: u32 = 38;

#[derive(Default, PartialEq, Eq, Clone, Copy, Debug)]
pub enum Mode {
    #[default]
    Stop,
    Play,
    Rec,
    Pause,
}

/// Demo sources: name, English and Italian description. In the real
/// application the list will come from Mixer.
pub const SOURCES: [(&str, &str, &str); 3] = [
    (
        "BASS",
        "Instrument input · demo",
        "Ingresso strumento · demo",
    ),
    ("CHROMIUM", "Browser audio · demo", "Audio browser · demo"),
    ("MIC", "Microphone · demo", "Microfono · demo"),
];

#[derive(Default)]
pub struct Tape {
    /// Synthetic peak per frame, linear 0..1.
    pub peaks: Vec<f64>,
    pub pos: usize,
    pub mode: Mode,
    pub selection: Range<usize>,
    pub zoom: usize,
    /// First visible frame.
    pub scroll: usize,
    /// Cut history: insertion point and removed frames.
    pub undo: Vec<(usize, Vec<f64>)>,
    /// Source for the next recording.
    pub source: u32,
    /// Source of each recorded frame, to colour the waveform.
    pub origin: Vec<u8>,
    /// Generate demo levels while recording.
    pub synthetic: bool,
    /// Level of the source while not recording or playing (live meter).
    pub input: f64,
    /// Winding: −1 rewind, +1 fast forward, 0 none.
    pub wind: i8,
    hold: (f64, u32),
    /// Meter bar with studio ballistics: instant rise, gradual fall.
    shown: f64,
    /// Number readout: the highest level of the last quarter second.
    readout: f64,
    window: (f64, u32),
}

/// Meter fall per tick: about 18 dB per second.
const FALL: f64 = 0.92;
/// Ticks per readout update (4 per second).
const READOUT_TICKS: u32 = 6;

impl Tape {
    /// No frames yet.
    pub fn empty() -> Self {
        Self {
            zoom: 1,
            ..Self::default()
        }
    }
    /// Thirty seconds of synthetic levels, so the demo opens on a take.
    pub fn new() -> Self {
        let mut t = Self::empty();
        t.synthetic = true;
        t.mode = Mode::Rec;
        for _ in 0..30 * RATE {
            t.tick()
        }
        t.stop();
        // The meter starts quiet, not with the last generated level.
        t.hold = (0., 0);
        t.shown = 0.;
        t.readout = 0.;
        t.window = (0., 0);
        t
    }
    pub fn len(&self) -> usize {
        self.peaks.len()
    }
    pub fn busy(&self) -> bool {
        matches!(self.mode, Mode::Rec | Mode::Play)
    }
    pub fn can_edit(&self) -> bool {
        !self.busy()
    }

    // Transport
    pub fn rec(&mut self) {
        if self.busy() {
            return;
        }
        self.mode = Mode::Rec;
        self.selection = 0..0;
        self.pos = self.len();
    }
    pub fn play(&mut self) {
        if self.mode == Mode::Rec || self.peaks.is_empty() {
            return;
        }
        self.wind = 0;
        if self.pos >= self.len() {
            self.pos = 0
        }
        self.mode = Mode::Play;
        self.follow();
    }
    pub fn pause(&mut self) {
        match self.mode {
            Mode::Play => self.mode = Mode::Pause,
            Mode::Pause => self.play(),
            _ => {}
        }
    }
    /// Space bar: play, pause or resume.
    pub fn toggle(&mut self) {
        match self.mode {
            Mode::Play | Mode::Pause => self.pause(),
            Mode::Stop => self.play(),
            Mode::Rec => {}
        }
    }
    pub fn stop(&mut self) {
        self.wind = 0;
        self.mode = Mode::Stop;
        self.pos = 0;
        self.follow();
    }
    pub fn seek(&mut self, i: usize) {
        if self.mode == Mode::Rec {
            return;
        }
        self.pos = i.min(self.len());
        if self.mode == Mode::Play && self.pos == self.len() {
            self.mode = Mode::Stop
        }
        self.follow();
    }
    pub fn nudge(&mut self, seconds: isize) {
        let i = self.pos as isize + seconds * RATE as isize;
        self.seek(i.max(0) as usize)
    }

    /// Start winding (−1 rewind, +1 fast forward); the same key again stops.
    /// Playback stops first, like on a tape deck.
    pub fn wind(&mut self, dir: i8) {
        if self.mode == Mode::Rec || self.peaks.is_empty() {
            return;
        }
        if matches!(self.mode, Mode::Play | Mode::Pause) {
            self.mode = Mode::Stop;
        }
        self.wind = if self.wind == dir { 0 } else { dir };
    }

    pub fn tick(&mut self) {
        if self.wind != 0 {
            let i = self.pos as isize + isize::from(self.wind) * WIND as isize;
            let end = self.len() as isize;
            if i <= 0 || i >= end {
                self.wind = 0;
            }
            self.pos = i.clamp(0, end) as usize;
            self.follow();
        }
        match self.mode {
            Mode::Rec if self.synthetic => {
                let i = self.len() as f64;
                let s = self.source.min(SOURCES.len() as u32 - 1) as usize;
                let pulse = (i * [0.085, 0.14, 0.047][s]).sin().abs();
                self.peaks
                    .push(0.035 + 0.9 * pulse.powi(3) * (0.4 + 0.6 * (i * 17.3).sin().abs()));
                self.origin.push(s as u8);
                self.pos = self.len();
                self.follow();
            }
            // Live playback positions come from PipeWire (`show`).
            Mode::Play if self.synthetic => {
                self.pos = (self.pos + 1).min(self.len());
                if self.pos == self.len() {
                    self.mode = Mode::Stop
                }
                self.follow();
            }
            _ => {}
        }
        let level = self.level();
        self.shown = if level >= self.shown {
            level
        } else {
            (self.shown * FALL).max(level)
        };
        self.window = (self.window.0.max(level), self.window.1 + 1);
        if self.window.1 >= READOUT_TICKS {
            self.readout = self.window.0;
            self.window = (0., 0);
        }
        if level >= self.hold.0 {
            self.hold = (level, HOLD_TICKS)
        } else if self.hold.1 > 0 {
            self.hold.1 -= 1
        } else {
            self.hold.0 *= 0.92
        }
    }
    /// Simulated meter value at the cursor, 0 when idle.
    pub fn level(&self) -> f64 {
        if !self.busy() {
            return self.input;
        }
        if self.pos == 0 {
            return 0.;
        }
        self.peaks.get(self.pos - 1).copied().unwrap_or(0.)
    }
    /// Level for the meter bar, with ballistics.
    pub fn meter(&self) -> f64 {
        self.shown
    }
    /// Level for the dB number, updated four times a second.
    pub fn readout(&self) -> f64 {
        self.readout
    }
    pub fn peak_hold(&self) -> f64 {
        self.hold.0
    }

    /// Move the cursor to the playing position reported by PipeWire.
    pub fn show(&mut self, i: usize) {
        self.pos = i.min(self.len());
        self.follow();
    }
    /// Replace the take with the peaks of a file.
    pub fn load(&mut self, peaks: Vec<f64>, origin: u8) {
        *self = Self::empty();
        self.origin = vec![origin; peaks.len()];
        self.peaks = peaks;
    }

    /// Append one measured peak while recording live.
    pub fn push(&mut self, peak: f64, origin: u8) {
        if self.mode != Mode::Rec {
            return;
        }
        self.peaks.push(peak.clamp(0., 1.));
        self.origin.push(origin);
        self.pos = self.len();
        self.follow();
    }

    // Editing
    pub fn select(&mut self, a: usize, b: usize) {
        let (a, b) = (a.min(self.len()), b.min(self.len()));
        self.selection = a.min(b)..a.max(b);
    }
    pub fn cut(&mut self) {
        if self.selection.is_empty() || !self.can_edit() {
            return;
        }
        let r = std::mem::take(&mut self.selection);
        self.pos = r.start;
        self.origin.drain(r.clone());
        self.undo.push((r.start, self.peaks.drain(r).collect()));
        self.clamp_scroll();
    }
    pub fn restore(&mut self) {
        if !self.can_edit() {
            return;
        }
        if let Some((i, v)) = self.undo.pop() {
            let i = i.min(self.len());
            // Undo restores frames only: their source colour is the one
            // nearest the insertion point, which is enough for the demo.
            let o = self.origin.get(i).or(self.origin.last()).copied();
            self.origin
                .splice(i..i, std::iter::repeat_n(o.unwrap_or(0), v.len()));
            self.selection = i..i + v.len();
            self.pos = i;
            self.peaks.splice(i..i, v);
            self.follow();
        }
    }

    // View
    pub fn span(&self) -> usize {
        (self.len().max(MIN_FULL_SPAN) / self.zoom.max(1)).max(1)
    }
    pub fn view(&self) -> Range<usize> {
        self.scroll..self.scroll + self.span()
    }
    pub fn can_zoom_in(&self) -> bool {
        self.len().max(MIN_FULL_SPAN) / (self.zoom.max(1) * 2) >= MIN_SPAN
    }
    pub fn zoom_in(&mut self) {
        if self.can_zoom_in() {
            self.zoom *= 2;
            self.center(self.focus());
        }
    }
    pub fn zoom_out(&mut self) {
        if self.zoom > 1 {
            self.zoom /= 2;
            self.center(self.focus());
        }
    }
    /// Zoom in (`dir` > 0) or out keeping the frame under the pointer, at a
    /// horizontal fraction of the waveform, where it is.
    pub fn zoom_at(&mut self, fraction: f64, dir: i32) {
        let fraction = fraction.clamp(0., 1.);
        let i = self.scroll as f64 + fraction * self.span() as f64;
        if dir > 0 && self.can_zoom_in() {
            self.zoom *= 2;
        } else if dir < 0 && self.zoom > 1 {
            self.zoom /= 2;
        } else {
            return;
        }
        self.scroll = (i - fraction * self.span() as f64).max(0.).round() as usize;
        self.clamp_scroll();
    }
    /// Frame index under a horizontal fraction of the waveform.
    pub fn at(&self, fraction: f64) -> usize {
        let i = self.scroll as f64 + fraction.clamp(0., 1.) * self.span() as f64;
        (i.round() as usize).min(self.len())
    }
    /// Put the start of the view at `frame` (the scroll bar).
    pub fn scroll_to(&mut self, frame: usize) {
        self.scroll = frame;
        self.clamp_scroll();
    }
    pub fn scroll_by(&mut self, frames: isize) {
        self.scroll = (self.scroll as isize + frames).max(0) as usize;
        self.clamp_scroll();
    }
    pub fn center(&mut self, i: usize) {
        self.scroll = i.saturating_sub(self.span() / 2);
        self.clamp_scroll();
    }
    /// Zoom around the selection when there is one, else the cursor.
    fn focus(&self) -> usize {
        if self.selection.is_empty() {
            self.pos
        } else {
            (self.selection.start + self.selection.end) / 2
        }
    }
    /// Page the view when the cursor leaves it, like a tape counter display.
    fn follow(&mut self) {
        let n = self.span();
        if self.pos < self.scroll || self.pos >= self.scroll + n {
            self.scroll = self.pos.saturating_sub(n / 10);
        }
        self.clamp_scroll();
    }
    fn clamp_scroll(&mut self) {
        self.scroll = self.scroll.min(self.len().saturating_sub(self.span()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editing() {
        let mut t = Tape::new();
        let before = t.peaks.clone();
        t.select(85, 23);
        t.cut();
        assert_eq!(t.len(), 688);
        assert_eq!(t.origin.len(), t.len());
        t.select(0, 10);
        t.cut();
        assert_eq!(t.len(), 678);
        t.restore();
        t.restore();
        assert_eq!(t.peaks, before);
        assert_eq!(t.origin.len(), t.len());
        assert!(t.undo.is_empty());
    }
    #[test]
    fn no_edit_while_busy() {
        let mut t = Tape::new();
        t.select(10, 20);
        t.play();
        t.cut();
        assert_eq!(t.len(), 750);
        t.stop();
        t.rec();
        assert!(t.selection.is_empty());
    }
    #[test]
    fn transport() {
        let mut t = Tape::new();
        t.rec();
        t.tick();
        assert_eq!(t.pos, 751);
        t.stop();
        t.play();
        t.tick();
        assert_eq!(t.pos, 1);
        t.pause();
        t.tick();
        assert_eq!(t.pos, 1);
        t.toggle();
        assert_eq!(t.mode, Mode::Play);
        t.seek(t.len());
        assert_eq!(t.mode, Mode::Stop);
    }
    #[test]
    fn meter_is_safe_at_start() {
        let mut t = Tape::new();
        t.mode = Mode::Play;
        t.pos = 0;
        assert_eq!(t.level(), 0.);
        let mut e = Tape::empty();
        e.play();
        e.tick();
        assert_eq!(e.mode, Mode::Stop);
    }
    #[test]
    fn start_keeps_playing() {
        let mut t = Tape::new();
        t.play();
        for _ in 0..50 {
            t.tick();
        }
        assert!(t.pos > 0 && t.mode == Mode::Play);
        t.seek(0);
        assert_eq!((t.pos, t.mode), (0, Mode::Play), "back to 0, still playing");
        t.tick();
        assert!(t.pos > 0, "goes on from the start");
    }

    #[test]
    fn scroll_bar_reaches_both_ends() {
        let mut t = Tape::new();
        for _ in 0..6 {
            t.zoom_in();
        }
        assert!(t.span() < t.len() / 4, "{} of {}", t.span(), t.len());
        t.scroll_to(usize::MAX);
        assert_eq!(t.view().end, t.len(), "last frame reachable");
        t.scroll_to(0);
        assert_eq!(t.view().start, 0);
        t.scroll_to(t.len() / 2);
        assert_eq!(t.scroll, t.len() / 2);
    }
    #[test]
    fn view_is_stable_on_seek() {
        let mut t = Tape::new();
        t.zoom_in();
        t.zoom_in();
        let v = t.view();
        let inside = v.start + v.len() / 3;
        t.seek(inside);
        assert_eq!(t.view(), v, "a click inside the view must not move it");
        t.seek(t.len() - 1);
        assert!(t.view().contains(&(t.len() - 1)));
        assert!(t.view().end <= t.len());
    }
    #[test]
    fn live_takes_are_not_synthetic() {
        let mut t = Tape::empty();
        t.mode = Mode::Rec;
        t.tick();
        assert!(t.peaks.is_empty());
        t.push(1.5, 2);
        t.push(0.25, 2);
        assert_eq!((t.peaks.clone(), t.pos), (vec![1., 0.25], 2));
        t.stop();
        t.push(0.5, 0);
        assert_eq!(t.len(), 2, "no peaks after stop");
    }
    #[test]
    fn live_playback_follows_reported_positions() {
        let mut t = Tape::empty();
        t.load(vec![0.5; 500], 1);
        t.play();
        t.tick();
        assert_eq!(t.pos, 0, "no synthetic advance");
        t.zoom_in();
        t.zoom_in();
        t.show(400);
        assert!(t.view().contains(&400));
        t.show(9999);
        assert_eq!(t.pos, 500);
    }
    #[test]
    fn winding() {
        let mut t = Tape::new();
        t.play();
        t.tick();
        t.wind(1);
        assert_eq!((t.mode, t.wind), (Mode::Stop, 1), "playback stops");
        let p = t.pos;
        t.tick();
        assert_eq!(t.pos, p + WIND);
        t.wind(1);
        assert_eq!(t.wind, 0, "same key again stops");
        t.wind(-1);
        for _ in 0..200 {
            t.tick();
        }
        assert_eq!((t.pos, t.wind), (0, 0), "stops at the start");
        t.wind(1);
        t.play();
        assert_eq!((t.mode, t.wind), (Mode::Play, 0));
        let mut e = Tape::empty();
        e.wind(1);
        assert_eq!(e.wind, 0, "nothing to wind");
        e.input = 0.5;
        assert_eq!(e.level(), 0.5, "idle meter shows the input");
    }
    #[test]
    fn meter_ballistics() {
        let mut t = Tape::empty();
        t.input = 1.;
        t.tick();
        assert_eq!(t.meter(), 1., "instant rise");
        t.input = 0.;
        t.tick();
        assert!((t.meter() - FALL).abs() < 1e-9, "gradual fall");
        for _ in 0..100 {
            t.tick();
        }
        assert!(t.meter() < 0.001);
        // The number holds the loudest value of each quarter second.
        let mut t = Tape::empty();
        for i in 0..READOUT_TICKS {
            t.input = if i == 2 { 0.5 } else { 0.1 };
            t.tick();
        }
        assert_eq!(t.readout(), 0.5);
    }
    #[test]
    fn zoom_keeps_the_frame_under_the_pointer() {
        let mut t = Tape::new();
        let before = t.at(0.25);
        t.zoom_at(0.25, 1);
        assert_eq!(t.zoom, 2);
        assert!(
            t.at(0.25).abs_diff(before) <= 1,
            "{} vs {before}",
            t.at(0.25)
        );
        t.zoom_at(0.25, -1);
        assert_eq!((t.zoom, t.scroll), (1, 0));
        t.zoom_at(0.5, -1);
        assert_eq!(t.zoom, 1, "no zoom below 1");
    }
    #[test]
    fn zoom_limits() {
        let mut t = Tape::new();
        while t.can_zoom_in() {
            t.zoom_in();
        }
        assert!(t.span() >= MIN_SPAN);
        let fraction = t.at(1.0) - t.at(0.0);
        assert_eq!(fraction, t.span());
    }
}
