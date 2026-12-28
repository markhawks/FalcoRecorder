//! Cairo painting for the waveform screen, the overview strip and the LED
//! meter. Colours follow FalcoMixer's studio-dark palette
//! (`themes/studio-dark/palette.toml`); the code is Recorder's own.
use crate::demo::{Mode, RATE, Tape};
use crate::i18n::tr;
use gtk4::cairo::{Context, FontSlant, FontWeight, LinearGradient};

/// Strip accents from FalcoMixer's palette: bass, browser, mic, master.
pub const ACCENT: [u32; 4] = [0x16e7dd, 0x20baff, 0xbf83ff, 0xffca42];
const AMBER: u32 = 0xffca42;
const REC: u32 = 0xff4f45;
const RULER: f64 = 24.;

fn rgb(n: u32) -> (f64, f64, f64) {
    let c = |s: u32| f64::from((n >> s) & 0xff) / 255.;
    (c(16), c(8), c(0))
}
fn ink(c: &Context, n: u32, a: f64) {
    let (r, g, b) = rgb(n);
    c.set_source_rgba(r, g, b, a)
}
fn fill(c: &Context) {
    // Cairo errors are sticky on the context and only mean nothing is drawn.
    let _ = c.fill();
}
fn text(c: &Context, x: f64, y: f64, s: &str) {
    c.move_to(x, y);
    let _ = c.show_text(s);
}

/// `MM:SS.cc` from a frame count.
pub fn clock(i: usize) -> String {
    let cs = i * 100 / RATE;
    format!("{:02}:{:02}.{:02}", cs / 6000, cs / 100 % 60, cs % 100)
}

/// Ruler step in frames giving roughly 6–12 labels for the visible span.
fn grid_step(span: usize, width: f64) -> usize {
    let seconds = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600];
    let wanted = (width / 110.).max(2.);
    let s = seconds
        .iter()
        .copied()
        .find(|&s| (span / RATE) as f64 / s as f64 <= wanted)
        .unwrap_or(600);
    s * RATE
}

pub fn wave(t: &Tape, c: &Context, w: f64, h: f64) {
    let g = LinearGradient::new(0., 0., 0., h);
    g.add_color_stop_rgb(0., 0.03, 0.055, 0.065);
    g.add_color_stop_rgb(1., 0.045, 0.08, 0.09);
    let _ = c.set_source(&g);
    let _ = c.paint();
    // Ruler band
    ink(c, 0x0b1214, 1.);
    c.rectangle(0., 0., w, RULER);
    fill(c);
    ink(c, 0x2b3a3e, 1.);
    c.rectangle(0., RULER - 1., w, 1.);
    fill(c);

    let v = t.view();
    let span = v.len() as f64;
    let x = |i: usize| (i as f64 - v.start as f64) * w / span;
    let mid = RULER + (h - RULER) / 2.;
    let amp = (h - RULER) * 0.44;

    c.select_font_face("monospace", FontSlant::Normal, FontWeight::Bold);
    c.set_font_size(11.);
    let step = grid_step(v.len(), w);
    let mut i = v.start.div_ceil(step) * step;
    while i <= v.end {
        let a = x(i).round();
        ink(c, 0x1d2a2d, 1.);
        c.rectangle(a, RULER, 1., h - RULER);
        fill(c);
        ink(c, 0x6f8589, 1.);
        c.rectangle(a, RULER - 7., 1., 6.);
        fill(c);
        ink(c, 0xa9c0c4, 1.);
        text(c, a + 4., 15., &clock(i)[..5]);
        i += step;
    }
    // Minor ticks at a fifth of the step.
    ink(c, 0x40565a, 1.);
    let minor = (step / 5).max(1);
    let mut i = v.start.div_ceil(minor) * minor;
    while i <= v.end {
        c.rectangle(x(i).round(), RULER - 4., 1., 3.);
        i += minor;
    }
    fill(c);
    // Centre line and -6 dB guides
    ink(c, 0x1f3236, 1.);
    c.rectangle(0., mid.round(), w, 1.);
    for k in [-1., 1.] {
        c.rectangle(0., (mid + k * amp * 0.5).round(), w, 1.);
    }
    fill(c);

    if t.peaks.is_empty() {
        c.select_font_face("sans-serif", FontSlant::Normal, FontWeight::Bold);
        c.set_font_size(15.);
        ink(c, 0x7f9a9e, 1.);
        let (a, b) = (
            tr("No take in memory.", "Nessuna ripresa in memoria."),
            if t.synthetic {
                tr(
                    "Press REC to generate simulated levels.",
                    "Premi REC per generare livelli simulati.",
                )
            } else {
                tr(
                    "Press REC to record the selected source into a WAV file.",
                    "Premi REC per registrare la sorgente scelta in un file WAV.",
                )
            },
        );
        text(c, 18., mid - 8., a);
        text(c, 18., mid + 14., b);
        return;
    }

    // Selection under the bars
    let sel = &t.selection;
    if !sel.is_empty() {
        let (a, b) = (x(sel.start), x(sel.end));
        ink(c, AMBER, 0.17);
        c.rectangle(a, RULER, b - a, h - RULER);
        fill(c);
        ink(c, AMBER, 0.85);
        c.rectangle(a, RULER, 1., h - RULER);
        c.rectangle(b - 1., RULER, 1., h - RULER);
        fill(c);
        ink(c, AMBER, 0.35);
        c.rectangle(a, 0., b - a, RULER - 1.);
        fill(c);
    }

    // Bars: one per pixel column when zoomed out, one per frame when zoomed in.
    let frames_per_px = span / w;
    let columns = if frames_per_px > 1. {
        w as usize
    } else {
        v.len()
    };
    let bar = w / columns as f64;
    let gap = if bar > 4. { 1. } else { 0. };
    for col in 0..columns {
        let i0 = v.start + (col as f64 * span / columns as f64) as usize;
        let i1 = (v.start + ((col + 1) as f64 * span / columns as f64) as usize).max(i0 + 1);
        if i0 >= t.len() {
            break;
        }
        let i1 = i1.min(t.len());
        let peak = t.peaks[i0..i1].iter().copied().fold(0., f64::max);
        let src = t.origin.get(i0).copied().unwrap_or(0) as usize;
        let played = i0 < t.pos;
        let alpha = if t.busy() && !played { 0.5 } else { 1. };
        let selected = i0 >= sel.start && i0 < sel.end;
        ink(c, if selected { AMBER } else { ACCENT[src] }, alpha);
        let y = (peak * amp).max(0.5);
        c.rectangle(col as f64 * bar, mid - y, (bar - gap).max(1.), 2. * y);
        fill(c);
    }
    // End of take marker
    if t.len() <= v.end {
        ink(c, 0x6f8589, 0.8);
        c.rectangle(x(t.len()).min(w - 1.), RULER, 1., h - RULER);
        fill(c);
    }

    // Cursor with a head in the ruler; red while recording.
    let colour = if t.mode == Mode::Rec { REC } else { AMBER };
    let px = x(t.pos).clamp(0., w - 2.);
    ink(c, colour, 0.25);
    c.rectangle(px - 2., RULER, 6., h - RULER);
    fill(c);
    ink(c, colour, 1.);
    c.rectangle(px, RULER - 2., 2., h - RULER + 2.);
    fill(c);
    c.move_to(px - 5., RULER - 11.);
    c.line_to(px + 7., RULER - 11.);
    c.line_to(px + 1., RULER - 2.);
    c.close_path();
    fill(c);
}

/// Whole-take strip with the visible window, for navigation when zoomed.
pub fn overview(t: &Tape, c: &Context, w: f64, h: f64) {
    ink(c, 0x080d0f, 1.);
    let _ = c.paint();
    let n = t.len().max(1) as f64;
    let mid = h / 2.;
    for col in 0..w as usize {
        let i0 = (col as f64 * n / w) as usize;
        let i1 = (((col + 1) as f64 * n / w) as usize)
            .max(i0 + 1)
            .min(t.len());
        if i0 >= t.len() {
            break;
        }
        let peak = t.peaks[i0..i1].iter().copied().fold(0., f64::max);
        let src = t.origin.get(i0).copied().unwrap_or(0) as usize;
        ink(c, ACCENT[src], 0.55);
        let y = (peak * (h / 2. - 2.)).max(0.5);
        c.rectangle(col as f64, mid - y, 1., 2. * y);
    }
    fill(c);
    let len = t.len().max(t.span()) as f64;
    let v = t.view();
    let (a, b) = (v.start as f64 * w / len, v.end as f64 * w / len);
    if t.zoom > 1 {
        ink(c, 0xffffff, 0.08);
        c.rectangle(a, 0., b - a, h);
        fill(c);
        ink(c, 0xd8e6e8, 0.75);
        c.set_line_width(1.);
        c.rectangle(a + 0.5, 0.5, (b - a - 1.).max(1.), h - 1.);
        let _ = c.stroke();
    }
    if !t.selection.is_empty() {
        ink(c, AMBER, 0.45);
        let (s, e) = (t.selection.start as f64, t.selection.end as f64);
        c.rectangle(s * w / len, h - 3., ((e - s) * w / len).max(1.), 3.);
        fill(c);
    }
    ink(c, if t.mode == Mode::Rec { REC } else { AMBER }, 1.);
    c.rectangle((t.pos as f64 * w / len).min(w - 1.), 0., 1.5, h);
    fill(c);
}

/// Horizontal LED meter, dBFS -60..0, 40 segments of 1.5 dB with
/// green / amber from -12 dB / red from -3 dB, a peak-hold segment and,
/// when there is room, a dB scale aligned with the segments.
/// Two thin meters, left over right, each with its letter.
pub fn stereo(c: &Context, w: f64, h: f64, left: f64, right: f64) {
    let lw = 12.;
    let row = (h - 2.) / 2.;
    c.select_font_face("sans-serif", FontSlant::Normal, FontWeight::Bold);
    c.set_font_size(9.);
    for (i, (name, v)) in [("L", left), ("R", right)].into_iter().enumerate() {
        let y = i as f64 * (row + 2.);
        ink(c, 0xaabdc1, 1.);
        text(c, 1., y + row / 2. + 3., name);
        let _ = c.save();
        c.translate(lw, y);
        meter(c, w - lw, row, v, 0.);
        let _ = c.restore();
    }
}

pub fn meter(c: &Context, w: f64, h: f64, peak: f64, hold: f64) {
    const N: i32 = 40;
    let scale = h >= 28.;
    let band = if scale { h - 14. } else { h };
    let pad = 3.;
    let step = (w - 2. * pad) / f64::from(N);
    ink(c, 0x050909, 1.);
    c.rectangle(0., 0., w, band);
    fill(c);
    let db = |p: f64| if p > 0. { 20. * p.log10() } else { -120. };
    let (now, held) = (db(peak), db(hold));
    let hold_seg = ((held + 60.) / 1.5).ceil() as i32 - 1;
    for j in 0..N {
        let top = f64::from(j - N + 1) * 1.5;
        let colour = if top >= -3. {
            0xff5353
        } else if top >= -12. {
            0xffbd3d
        } else {
            0x41eb96
        };
        let lit = now >= top || (j == hold_seg && held > -60.);
        ink(c, colour, if lit { 1. } else { 0.13 });
        c.rectangle(
            pad + f64::from(j) * step,
            pad,
            (step - 2.).max(step * 0.6),
            band - 2. * pad,
        );
        fill(c);
    }
    if !scale {
        return;
    }
    c.select_font_face("sans-serif", FontSlant::Normal, FontWeight::Bold);
    c.set_font_size(10.);
    for mark in [-60, -48, -36, -24, -18, -12, -6, 0] {
        // Right edge of the segment that lights at this level.
        let x = pad + (f64::from(mark) + 60.) / 1.5 * step - 1.;
        ink(c, 0x6f8589, 1.);
        c.rectangle(x.round(), band + 1., 1., 3.);
        fill(c);
        let s = if mark == 0 {
            "0 dB".to_string()
        } else {
            mark.to_string()
        };
        let tw = c.text_extents(&s).map_or(0., |e| e.x_advance());
        let tx = (x - tw / 2.).clamp(0., w - tw);
        ink(c, 0xaabdc1, 1.);
        text(c, tx, h - 1., &s);
    }
}

/// Small status LED, like the one next to "Demo" in FalcoMixer.
pub fn led(c: &Context, w: f64, h: f64, colour: u32) {
    let (x, y, r) = (w / 2., h / 2., w.min(h) / 2. - 1.5);
    ink(c, colour, 0.28);
    c.arc(x, y, r + 1.5, 0., std::f64::consts::TAU);
    fill(c);
    ink(c, colour, 1.);
    c.arc(x, y, r * 0.72, 0., std::f64::consts::TAU);
    fill(c);
    ink(c, 0xffffff, 0.55);
    c.arc(
        x - r * 0.22,
        y - r * 0.25,
        r * 0.22,
        0.,
        std::f64::consts::TAU,
    );
    fill(c);
}

/// Spinning reels of the cassette drawing.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Reels {
    /// Hub angles, radians.
    pub left: f64,
    pub right: f64,
    /// Share of the tape wound on the right reel, 0..1.
    pub wound: f64,
}

/// Hub and full-pack radius, as a share of the drawing height.
const HUB: f64 = 0.1;
const PACK: f64 = 0.36;

impl Reels {
    fn radius(share: f64, h: f64) -> (f64, f64) {
        let (a, b) = (HUB * h, PACK * h);
        let r = |s: f64| (a * a + s.clamp(0., 1.) * (b * b - a * a)).sqrt();
        (r(1. - share), r(share))
    }
    /// Turn the reels for one tick at `speed` (1 = playing, negative =
    /// rewinding). The tape moves at constant speed, so the fuller reel
    /// turns slower, as on a real cassette.
    pub fn turn(&mut self, wound: f64, speed: f64) {
        self.wound = wound.clamp(0., 1.);
        let (l, r) = Self::radius(self.wound, 1.);
        let v = 0.035 * speed;
        self.left += v / l;
        self.right += v / r;
        let tau = std::f64::consts::TAU;
        self.left %= tau;
        self.right %= tau;
    }
}

fn rounded(c: &Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    use std::f64::consts::{FRAC_PI_2, PI};
    c.new_sub_path();
    c.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.);
    c.arc(x + w - r, y + h - r, r, 0., FRAC_PI_2);
    c.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
    c.arc(x + r, y + r, r, PI, 1.5 * PI);
    c.close_path();
}

fn hub(c: &Context, x: f64, y: f64, r: f64, angle: f64) {
    ink(c, 0xe8e4da, 1.);
    c.arc(x, y, r, 0., std::f64::consts::TAU);
    fill(c);
    ink(c, 0x101416, 1.);
    c.arc(x, y, r * 0.62, 0., std::f64::consts::TAU);
    fill(c);
    // Six teeth pointing inwards.
    ink(c, 0xe8e4da, 1.);
    for i in 0..6 {
        let a = angle + f64::from(i) * std::f64::consts::TAU / 6.;
        let _ = c.save();
        c.translate(x, y);
        c.rotate(a);
        c.rectangle(r * 0.3, -r * 0.1, r * 0.36, r * 0.2);
        fill(c);
        let _ = c.restore();
    }
}

/// A small compact cassette whose reels follow the transport. `colour` is
/// the label stripe; `rec` tints the window red.
pub fn cassette(c: &Context, w: f64, h: f64, reels: &Reels, colour: u32, rec: bool) {
    // Keep the shape of a real cassette (about 10 × 6.3) inside the area.
    let ch = h.min(w / 1.6) - 2.;
    let cw = ch * 1.6;
    let _ = c.save();
    c.translate((w - cw) / 2., (h - ch) / 2.);
    let (w, h) = (cw, ch);
    // Shell.
    let g = LinearGradient::new(0., 0., 0., h);
    g.add_color_stop_rgb(0., 0.2, 0.22, 0.24);
    g.add_color_stop_rgb(1., 0.1, 0.11, 0.12);
    rounded(c, 0.5, 0.5, w - 1., h - 1., h * 0.07);
    let _ = c.set_source(&g);
    let _ = c.fill_preserve();
    ink(c, 0x6a767b, 1.);
    c.set_line_width(1.);
    let _ = c.stroke();
    for (x, y) in [
        (0.05, 0.08),
        (0.95, 0.08),
        (0.05, 0.92),
        (0.95, 0.92),
        (0.5, 0.92),
    ] {
        ink(c, 0x07090a, 1.);
        c.arc(w * x, h * y, h * 0.028, 0., std::f64::consts::TAU);
        fill(c);
    }
    // Label with a coloured stripe and the window.
    rounded(c, w * 0.09, h * 0.08, w * 0.82, h * 0.6, h * 0.04);
    ink(c, 0xd8d2c2, 1.);
    fill(c);
    ink(c, colour, 1.);
    c.rectangle(w * 0.09, h * 0.17, w * 0.82, h * 0.06);
    fill(c);
    ink(c, 0x2a2e31, 1.);
    c.select_font_face("Sans", FontSlant::Normal, FontWeight::Bold);
    c.set_font_size(h * 0.09);
    text(c, w * 0.13, h * 0.155, "FALCO");
    let (wx, wy, ww, wh) = (w * 0.24, h * 0.3, w * 0.52, h * 0.3);
    rounded(c, wx, wy, ww, wh, h * 0.05);
    ink(c, if rec { 0x1c0b0a } else { 0x0b1012 }, 1.);
    let _ = c.fill_preserve();
    let _ = c.save();
    c.clip();
    let (y, lx, rx) = (wy + wh / 2., w * 0.34, w * 0.66);
    let (rl, rr) = Reels::radius(reels.wound, h);
    ink(c, 0x4a3324, 1.);
    c.arc(lx, y, rl, 0., std::f64::consts::TAU);
    fill(c);
    c.arc(rx, y, rr, 0., std::f64::consts::TAU);
    fill(c);
    // Tinted window glass.
    ink(c, if rec { 0xff4036 } else { 0x9fd8ff }, 0.07);
    let _ = c.paint();
    let _ = c.restore();
    hub(c, lx, y, h * HUB, reels.left);
    hub(c, rx, y, h * HUB, reels.right);
    // Head opening and the tape running across it.
    c.move_to(w * 0.2, h);
    c.line_to(w * 0.26, h * 0.76);
    c.line_to(w * 0.74, h * 0.76);
    c.line_to(w * 0.8, h);
    ink(c, 0x15181a, 1.);
    fill(c);
    ink(c, 0x4a3324, 1.);
    c.set_line_width(h * 0.025);
    c.move_to(w * 0.12, h * 0.95);
    c.line_to(w * 0.88, h * 0.95);
    let _ = c.stroke();
    for x in [0.33, 0.67] {
        ink(c, 0x07090a, 1.);
        c.arc(w * x, h * 0.86, h * 0.035, 0., std::f64::consts::TAU);
        fill(c);
    }
    let _ = c.restore();
}

/// A tone knob: `v` from −1 to +1, centre straight up. The arc shows how
/// far it is from flat; `on` false greys it (bypassed or unavailable).
pub fn knob(c: &Context, w: f64, h: f64, v: f64, on: bool, focus: bool) {
    use std::f64::consts::PI;
    let (cx, cy) = (w / 2., h / 2. + 1.);
    let r = (w.min(h) / 2. - 3.).max(4.);
    let start = PI * 0.75;
    let sweep = PI * 1.5;
    let top = start + sweep / 2.;
    let at = top + v.clamp(-1., 1.) * sweep / 2.;
    c.set_line_width(3.);
    c.set_line_cap(gtk4::cairo::LineCap::Round);
    ink(c, 0x2a2e31, 1.);
    c.arc(cx, cy, r, start, start + sweep);
    let _ = c.stroke();
    if v != 0. {
        ink(c, if on { 0x2fd3c4 } else { 0x6a767b }, 1.);
        if at > top {
            c.arc(cx, cy, r, top, at);
        } else {
            c.arc(cx, cy, r, at, top);
        }
        let _ = c.stroke();
    }
    ink(c, if focus { 0x40565a } else { 0x1d2a2d }, 1.);
    c.arc(cx, cy, r - 4., 0., 2. * PI);
    fill(c);
    ink(c, if on { 0xd8e6e8 } else { 0x6f8589 }, 1.);
    c.set_line_width(2.);
    c.move_to(
        cx + (r - 11.).max(1.) * at.cos(),
        cy + (r - 11.).max(1.) * at.sin(),
    );
    c.line_to(cx + (r - 5.) * at.cos(), cy + (r - 5.) * at.sin());
    let _ = c.stroke();
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk4::cairo::{Format, ImageSurface};

    fn render(f: impl Fn(&Context, f64, f64), w: i32, h: i32) {
        let surface = ImageSurface::create(Format::ARgb32, w, h).unwrap();
        let c = Context::new(&surface).unwrap();
        f(&c, w.into(), h.into());
        c.status().unwrap();
    }
    #[test]
    fn cassette_reels() {
        let mut r = Reels::default();
        r.turn(0.1, 1.);
        assert!(r.left < r.right, "the full left reel turns slower: {r:?}");
        let before = r;
        r.turn(0.1, -8.);
        assert!(
            r.left < before.left || r.left > 5.,
            "rewinding turns backwards"
        );
        for (w, h) in [(130, 76), (20, 10), (1, 1)] {
            render(|c, w, h| cassette(c, w, h, &r, ACCENT[0], true), w, h);
        }
        // A larger picture to look at: target/draw-test/cassette.png.
        let surface = ImageSurface::create(Format::ARgb32, 520, 140).unwrap();
        let c = Context::new(&surface).unwrap();
        for (i, wound) in [0., 0.5, 1.].into_iter().enumerate() {
            let _ = c.save();
            c.translate(i as f64 * 175., 0.);
            let r = Reels {
                wound,
                left: 0.3,
                right: 1.1,
            };
            cassette(&c, 170., 140., &r, ACCENT[i], i == 2);
            let _ = c.restore();
        }
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/target/draw-test");
        std::fs::create_dir_all(dir).unwrap();
        drop(c);
        let stride = surface.stride() as usize;
        let bytes = gtk4::glib::Bytes::from(&*surface.take_data().unwrap());
        use gtk4::prelude::TextureExt;
        gtk4::gdk::MemoryTexture::new(
            520,
            140,
            gtk4::gdk::MemoryFormat::B8g8r8a8Premultiplied,
            &bytes,
            stride,
        )
        .save_to_png(format!("{dir}/cassette.png"))
        .unwrap();
    }
    #[test]
    fn paints_every_state() {
        let mut t = Tape::new();
        render(|c, w, h| wave(&t, c, w, h), 900, 240);
        t.select(100, 300);
        for _ in 0..4 {
            t.zoom_in();
        }
        render(|c, w, h| wave(&t, c, w, h), 900, 240);
        render(|c, w, h| overview(&t, c, w, h), 900, 26);
        // Tiny and empty surfaces must not panic.
        render(|c, w, h| wave(&t, c, w, h), 3, 30);
        let e = Tape::empty();
        render(|c, w, h| wave(&e, c, w, h), 300, 120);
        render(|c, w, h| overview(&e, c, w, h), 300, 20);
        render(|c, w, h| meter(c, w, h, 0.9, 0.95), 400, 18);
        render(|c, w, h| meter(c, w, h, 0., 0.), 400, 18);
        render(|c, w, h| meter(c, w, h, 0.5, 0.7), 400, 30);
    }
    #[test]
    fn clock_format() {
        assert_eq!(clock(0), "00:00.00");
        assert_eq!(clock(RATE * 61 + 1), "01:01.04");
    }
    #[test]
    fn grid_is_readable() {
        assert_eq!(grid_step(30 * RATE, 900.), 5 * RATE);
        assert_eq!(grid_step(2 * RATE, 900.), RATE);
    }
}
