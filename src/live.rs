//! Live mode, GTK side: source choice, recording, playback of the current
//! file, opening and saving under a new name, notices. Runs on the GTK
//! thread and is polled by the UI timer.
use crate::{
    decode,
    demo::{Mode, RATE, Tape},
    eq::{self, Tone},
    mp3,
    pw::{self, Cmd, Event, Kind, Source, Stop},
    wav,
};
use gtk4::glib;
use std::{
    io,
    path::{Path, PathBuf},
    sync::mpsc::sync_channel,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

/// Writer queue: PipeWire buffers are about 20 ms, so this is several seconds.
const QUEUE: usize = 256;

/// Something to tell the user, rendered in the current language by the UI.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    Saved {
        path: PathBuf,
        seconds: f64,
        /// Why capture ended, when it was not the user's STOP.
        why: Option<Stop>,
        /// Stopped at the WAV size limit (about 4 GiB).
        full: bool,
    },
    /// Capture ended before any audio arrived.
    Nothing(Option<Stop>),
    Failed(String),
    Recovered(Vec<PathBuf>),
    /// Recordings moved from the old "Falco Recorder" folder: how many,
    /// and where to.
    Moved(usize, PathBuf),
    NoSource,
    /// Opening, saving or playing a file went wrong.
    Error(String),
    Opened(PathBuf),
    /// The take was removed from the screen; the file stays in its folder.
    Cleared(PathBuf),
    /// The take was removed and its file moved to the Trash.
    Trashed(PathBuf),
    SavedAs(PathBuf),
    Loading(PathBuf),
}

/// The file shown, played and saved: the last recording or an opened WAV.
#[derive(Debug, Clone, PartialEq)]
pub struct Take {
    /// The WAV read for playback and saving.
    pub path: PathBuf,
    /// The file as the user knows it: `path` itself, or the MP3, FLAC…
    /// that was decoded into `path`.
    pub source: PathBuf,
    /// `path` is our temporary decoded copy, removed when no longer shown.
    pub decoded: bool,
    /// Segments last saved as MP3.
    saved: Option<wav::Segments>,
    pub rate: u32,
    pub channels: u16,
    pub frames: u64,
    /// What is kept after cuts; the file itself is never changed.
    pub segments: wav::Segments,
    /// Segments before each cut, for UNDO.
    pub undo: Vec<wav::Segments>,
}

impl Take {
    fn of(path: &Path) -> io::Result<Self> {
        let r = wav::Reader::open(path)?;
        Ok(Self {
            path: path.to_path_buf(),
            source: path.to_path_buf(),
            decoded: false,
            rate: r.info.rate,
            channels: r.info.channels,
            frames: r.info.frames,
            segments: vec![(0, r.info.frames)],
            undo: vec![],
            saved: None,
        })
    }
    /// The cuts as they are were written to a file (an MP3: the take stays
    /// the WAV it plays from).
    fn saved(&self) -> bool {
        self.saved.as_ref() == Some(&self.segments)
    }
    /// Cut (saved or not).
    pub fn edited(&self) -> bool {
        self.segments != [(0, self.frames)]
    }
    /// Frame of the edited timeline at a display position (1/25 s).
    fn frame(&self, pos: usize) -> u64 {
        (pos as u64 * u64::from(self.rate) / RATE as u64).min(wav::total(&self.segments))
    }
    fn pos(&self, frame: u64) -> usize {
        (frame * RATE as u64 / u64::from(self.rate.max(1))) as usize
    }
}

/// "Save as" writes MP3 for a name ending in .mp3, WAV otherwise.
pub fn is_mp3(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mp3"))
}

/// Reads (or decodes) a file and its peaks: the WAV to read, whether it is
/// a decoded copy, the peaks.
type Loading = JoinHandle<io::Result<(PathBuf, bool, Vec<f32>)>>;

struct Load {
    source: PathBuf,
    worker: Loading,
    cancel: Arc<AtomicBool>,
}

struct Rec {
    session: u32,
    writer: JoinHandle<Result<Option<wav::Saved>, String>>,
    capturing: bool,
    why: Option<Stop>,
    /// Name the file will have once complete.
    name: String,
}

pub struct Live {
    pw: pw::Handle,
    pub sources: Vec<Source>,
    pub default: Option<String>,
    /// `node.name` chosen by the user, remembered between sessions.
    pub chosen: Option<String>,
    /// Single channel to record, 0-based.
    pub pick: Option<u32>,
    pub fatal: Option<String>,
    pub dir: PathBuf,
    pub notice: Option<Notice>,
    /// Bumped whenever the source list or default changes.
    pub generation: u64,
    pub take: Option<Take>,
    /// Output for playback (`node.name`); `None` is the default output.
    pub play_target: Option<String>,
    rec: Option<Rec>,
    /// Session of the running playback stream.
    play: Option<u32>,
    loading: Option<Load>,
    /// Where opened compressed files are decoded.
    cache: PathBuf,
    saving: Option<(PathBuf, JoinHandle<io::Result<()>>)>,
    session: u32,
    saved_choice: PathBuf,
    /// Show the level of the source before REC (keeps the source open).
    pub meter_on: bool,
    /// Running level-only stream: session, source name, channel.
    meter: Option<(u32, String, Option<u32>)>,
    /// A meter stream that failed is not retried until the sources change.
    meter_block: Option<(u64, String, Option<u32>)>,
    meter_file: PathBuf,
    /// Recording level in dB (Recorder only: the device volume is the
    /// system's or FalcoMixer's).
    pub in_db: f64,
    /// Playback volume, 0 to 1 as the slider shows it.
    pub out_vol: f64,
    in_gain: std::sync::Arc<pw::Gain>,
    /// Output gains, left and right: volume, balance and mute together.
    out_gains: [std::sync::Arc<pw::Gain>; 2],
    /// Balance, −1 (left only) to +1 (right only).
    pub balance: f64,
    /// Mutes: what is recorded becomes silence, what is played is not
    /// heard. Not kept between runs, so a session never starts muted.
    /// `in_mute` is the Recorder's own, for monitors and applications: an
    /// input uses its system mute (`sys_mute`), the one GNOME shows.
    pub in_mute: bool,
    pub out_mute: bool,
    /// System mute of each input node, as PipeWire reports it.
    sys_mute: std::collections::HashMap<u32, bool>,
    /// `wpctl` could not be run: inputs fall back to the Recorder's mute.
    no_wpctl: bool,
    /// Output meter, left and right, with a gentle fall.
    out_level: [f64; 2],
    levels_file: PathBuf,
    /// Tone controls: `[recording, playback]`, kept in `tone_file`.
    pub tones: [Arc<Tone>; 2],
    tone_file: PathBuf,
}

/// Range of the recording level.
pub const IN_DB: std::ops::RangeInclusive<f64> = -30.0..=20.0;

/// Gain of a playback slider position: cubic, so the slider follows
/// loudness (as GNOME's volume does).
pub fn volume_gain(v: f64) -> f32 {
    v.clamp(0., 1.).powi(3) as f32
}

/// Tone settings file: one line per set, "rec" then "play", each with
/// bass, middle and treble in dB and 1 when bypassed.
pub fn read_tones(text: &str) -> [Arc<Tone>; 2] {
    ["rec", "play"].map(|name| {
        let mut db = [0.; 3];
        let mut bypass = false;
        if let Some(line) = text
            .lines()
            .find(|l| l.split_whitespace().next() == Some(name))
        {
            let mut v = line.split_whitespace().skip(1);
            for d in &mut db {
                *d = v
                    .next()
                    .and_then(|x| x.parse::<f64>().ok())
                    .filter(|x| x.is_finite())
                    .map_or(0., |x| x.clamp(-eq::RANGE, eq::RANGE));
            }
            bypass = v.next() == Some("1");
        }
        Tone::new(db, bypass)
    })
}

pub fn write_tones(t: &[Arc<Tone>; 2]) -> String {
    ["rec", "play"]
        .iter()
        .zip(t)
        .map(|(name, t)| {
            format!(
                "{name} {} {} {} {}\n",
                t.get(0),
                t.get(1),
                t.get(2),
                u8::from(t.bypassed())
            )
        })
        .collect()
}

/// Left and right output gains: volume, then balance (the far side is
/// turned down, the near side stays), then mute.
pub fn out_gains(vol: f64, balance: f64, mute: bool) -> [f32; 2] {
    if mute {
        return [0.; 2];
    }
    let v = volume_gain(vol);
    let b = balance.clamp(-1., 1.) as f32;
    [v * (1. - b).min(1.), v * (1. + b).min(1.)]
}

pub fn db_gain(db: f64) -> f32 {
    10f64.powf(db.clamp(*IN_DB.start(), *IN_DB.end()) / 20.) as f32
}

/// Colour index in `draw::ACCENT` for a kind of source.
pub fn accent(k: Kind) -> u8 {
    match k {
        Kind::Input => 0,
        Kind::App => 1,
        Kind::Monitor => 2,
    }
}

fn music_dir() -> PathBuf {
    glib::user_special_dir(glib::UserDirectory::Music)
        .unwrap_or_else(|| glib::home_dir().join("Music"))
}

pub fn default_dir() -> PathBuf {
    music_dir().join("FalcoRecorder")
}

/// Name of new recordings, before the date and time.
pub const PREFIX: &str = "FalcoRecorder ";
/// Folder and file names before the program was called FalcoRecorder.
const OLD_DIR: &str = "Falco Recorder";
const OLD_PREFIX: &str = "Falco Recorder ";

/// Move the recordings of the old default folder (Music/Falco Recorder)
/// into the new one, renaming "Falco Recorder …" files "FalcoRecorder …".
/// Nothing is ever overwritten or deleted: a name already taken gets a
/// number, and anything that cannot be moved stays where it was.
pub fn migrate_default() -> io::Result<usize> {
    migrate(&music_dir().join(OLD_DIR), &default_dir())
}

fn migrate(old: &Path, new: &Path) -> io::Result<usize> {
    // Only a real folder, never a link.
    if !old.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Ok(0);
    }
    // Finish interrupted recordings first; one still being written (by
    // another FalcoRecorder) leaves the whole folder for a later start.
    let _ = wav::recover(old, " (recovered)");
    let busy = std::fs::read_dir(old)?
        .flatten()
        .any(|e| e.file_name().to_string_lossy().ends_with(".wav.part"));
    if busy {
        return Ok(0);
    }
    let new_name = |name: &str| match name.strip_prefix(OLD_PREFIX) {
        Some(rest) => format!("{PREFIX}{rest}"),
        None => name.to_string(),
    };
    let mut moved = 0;
    if new.symlink_metadata().is_err() {
        // The usual case: one rename of the whole folder.
        std::fs::rename(old, new)?;
        for e in std::fs::read_dir(new)?.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            moved += 1;
            let to = new.join(new_name(&name));
            if to != e.path() && to.symlink_metadata().is_err() {
                let _ = std::fs::rename(e.path(), to);
            }
        }
        return Ok(moved);
    }
    // Both exist: move entry by entry.
    for e in std::fs::read_dir(old)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let mut to = new.join(new_name(&name));
        if to.symlink_metadata().is_ok() {
            if !name.ends_with(".wav") {
                continue;
            }
            to = wav::free_name(&to);
        }
        if std::fs::rename(e.path(), &to).is_ok() {
            moved += 1;
        }
    }
    // Removed only when empty.
    let _ = std::fs::remove_dir(old);
    Ok(moved)
}

impl Live {
    pub fn new(dir: PathBuf) -> Self {
        Self::with_config(dir, glib::user_config_dir().join("falcorecorder/source"))
    }
    /// `saved_choice`: file remembering the chosen source and channel.
    pub fn with_config(dir: PathBuf, saved_choice: PathBuf) -> Self {
        let saved = std::fs::read_to_string(&saved_choice).unwrap_or_default();
        let mut lines = saved.lines();
        let chosen = lines.next().map(str::to_string).filter(|s| !s.is_empty());
        let pick = lines.next().and_then(|p| p.parse().ok());
        let meter_file = saved_choice.with_file_name("meter");
        // Real runs decode into ~/.cache; tests next to their config.
        let cache = if saved_choice == glib::user_config_dir().join("falcorecorder/source") {
            decode::cache_dir()
        } else {
            saved_choice.with_file_name("decoded")
        };
        decode::clear_cache(&cache);
        let meter_on = std::fs::read_to_string(&meter_file).map_or(true, |s| s.trim() != "off");
        // "IN_DB OUT_VOL", e.g. "0 1".
        let levels_file = saved_choice.with_file_name("levels");
        let tone_file = saved_choice.with_file_name("tone");
        let tones = read_tones(&std::fs::read_to_string(&tone_file).unwrap_or_default());
        let levels = std::fs::read_to_string(&levels_file).unwrap_or_default();
        let mut l = levels.split_whitespace().map(|x| x.parse::<f64>().ok());
        let in_db = l
            .next()
            .flatten()
            .filter(|x| x.is_finite())
            .map_or(0., |x| x.clamp(*IN_DB.start(), *IN_DB.end()));
        let out_vol = l
            .next()
            .flatten()
            .filter(|x| x.is_finite())
            .map_or(1., |x| x.clamp(0., 1.));
        let balance = l
            .next()
            .flatten()
            .filter(|x| x.is_finite())
            .map_or(0., |x| x.clamp(-1., 1.));
        let (ok, failed): (Vec<_>, Vec<_>) = wav::recover(&dir, " (recovered)")
            .into_iter()
            .partition(Result::is_ok);
        let recovered: Vec<PathBuf> = ok.into_iter().filter_map(Result::ok).collect();
        let failed: Vec<String> = failed.into_iter().filter_map(Result::err).collect();
        Self {
            pw: pw::spawn(),
            sources: vec![],
            default: None,
            chosen,
            pick,
            fatal: None,
            dir,
            notice: if !failed.is_empty() {
                Some(Notice::Error(format!(
                    "recovery of interrupted recordings: {}",
                    failed.join("; ")
                )))
            } else {
                (!recovered.is_empty()).then_some(Notice::Recovered(recovered))
            },
            generation: 0,
            take: None,
            play_target: None,
            rec: None,
            play: None,
            loading: None,
            cache,
            saving: None,
            session: 0,
            saved_choice,
            meter_on,
            meter: None,
            meter_block: None,
            meter_file,
            in_db,
            out_vol,
            in_gain: pw::Gain::new(db_gain(in_db)),
            out_gains: {
                let [l, r] = out_gains(out_vol, balance, false);
                [pw::Gain::new(l), pw::Gain::new(r)]
            },
            balance,
            in_mute: false,
            sys_mute: Default::default(),
            no_wpctl: false,
            out_mute: false,
            out_level: [0.; 2],
            levels_file,
            tones,
            tone_file,
        }
    }

    /// The source REC would use: the user's choice if present, else the
    /// system default input, else the first input.
    pub fn current(&self) -> Option<&Source> {
        let by_name = |n: &Option<String>| {
            n.as_ref()
                .and_then(|n| self.sources.iter().find(|s| &s.name == n))
        };
        by_name(&self.chosen)
            .or_else(|| by_name(&self.default).filter(|s| s.kind == Kind::Input))
            .or_else(|| self.sources.iter().find(|s| s.kind == Kind::Input))
            .or(self.sources.first())
    }
    /// The remembered source is not available now.
    pub fn chosen_missing(&self) -> bool {
        self.chosen
            .as_ref()
            .is_some_and(|n| !self.sources.iter().any(|s| &s.name == n))
    }
    pub fn pick(&self) -> Option<u32> {
        let ch = self.current().map_or(0, |s| s.channels);
        self.pick.filter(|&p| p < ch && ch > 1)
    }

    pub fn choose(&mut self, index: usize) {
        let Some(s) = self.sources.get(index) else {
            return;
        };
        if self.chosen.as_deref() != Some(&s.name) {
            self.chosen = Some(s.name.clone());
            self.pick = None;
            self.remember();
        }
    }
    pub fn choose_channel(&mut self, pick: Option<u32>) {
        if self.pick != pick {
            self.pick = pick;
            self.remember();
        }
    }
    pub fn set_meter(&mut self, on: bool) {
        if self.meter_on != on {
            self.meter_on = on;
            if let Some(dir) = self.meter_file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = glib::file_set_contents(&self.meter_file, if on { b"on\n" } else { b"off\n" });
        }
    }
    /// Recording level in dB; applies at once, also during REC.
    pub fn set_in_db(&mut self, db: f64) {
        self.in_db = db.clamp(*IN_DB.start(), *IN_DB.end());
        self.apply_in();
        self.save_levels();
    }
    /// The input whose system mute the button switches, if any.
    pub fn system_input(&self) -> Option<u32> {
        let s = self.current().filter(|s| s.kind == Kind::Input)?;
        (!self.no_wpctl && self.sys_mute.contains_key(&s.id)).then_some(s.id)
    }
    /// What the mute button shows for the current source.
    pub fn source_muted(&self) -> bool {
        match self.system_input() {
            Some(id) => self.sys_mute[&id],
            None => self.in_mute,
        }
    }
    /// Mute the source. An input is muted for the whole system, as GNOME
    /// does (every application then hears silence); anything else only in
    /// the Recorder.
    pub fn set_in_mute(&mut self, on: bool) {
        match self.system_input() {
            Some(id) if self.sys_mute[&id] == on => {}
            Some(id) => {
                let run = std::process::Command::new("wpctl")
                    .args(["set-mute", &id.to_string(), if on { "1" } else { "0" }])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
                match run {
                    Ok(mut child) => {
                        // Shown at once; PipeWire then confirms it.
                        self.sys_mute.insert(id, on);
                        std::thread::spawn(move || child.wait());
                    }
                    Err(_) => {
                        self.no_wpctl = true;
                        self.in_mute = on;
                    }
                }
            }
            None => self.in_mute = on,
        }
        self.apply_in();
    }
    fn apply_in(&self) {
        let own = self.in_mute && self.system_input().is_none();
        self.in_gain.set(if own { 0. } else { db_gain(self.in_db) });
    }
    /// Playback volume (slider position 0–1); applies at once.
    pub fn set_out_vol(&mut self, v: f64) {
        self.out_vol = v.clamp(0., 1.);
        self.apply_out();
        self.save_levels();
    }
    /// Balance −1 (left) … +1 (right); applies at once.
    pub fn set_balance(&mut self, b: f64) {
        self.balance = b.clamp(-1., 1.);
        self.apply_out();
        self.save_levels();
    }
    pub fn set_out_mute(&mut self, on: bool) {
        self.out_mute = on;
        self.apply_out();
    }
    fn apply_out(&self) {
        let g = out_gains(self.out_vol, self.balance, self.out_mute);
        self.out_gains[0].set(g[0]);
        self.out_gains[1].set(g[1]);
    }
    /// Output meter for the display, left and right (call once per frame).
    pub fn out_meter(&mut self) -> [f64; 2] {
        for v in &mut self.out_level {
            *v *= 0.85;
        }
        self.out_level
    }
    /// Tone control `which` (0 recording, 1 playback): band in dB.
    pub fn set_tone(&mut self, which: usize, band: usize, db: f64) {
        self.tones[which].set(band, db);
        self.save_tones();
    }
    pub fn set_tone_bypass(&mut self, which: usize, on: bool) {
        self.tones[which].set_bypass(on);
        self.save_tones();
    }
    fn save_tones(&self) {
        if let Some(dir) = self.tone_file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = glib::file_set_contents(&self.tone_file, write_tones(&self.tones).as_bytes());
    }
    fn save_levels(&self) {
        if let Some(dir) = self.levels_file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = glib::file_set_contents(
            &self.levels_file,
            format!("{} {} {}\n", self.in_db, self.out_vol, self.balance).as_bytes(),
        );
    }
    /// The level stream is running.
    #[cfg(test)]
    pub fn metering(&self) -> bool {
        self.meter.is_some()
    }
    fn meter_off(&mut self) {
        // Only ever called with no recording running: Stop ends the meter.
        if self.meter.take().is_some() {
            self.pw.send(Cmd::Stop);
        }
    }
    /// Source and channel the meter should follow now, if any.
    fn meter_wanted(&self, tape: &Tape) -> Option<(String, Option<u32>)> {
        if !self.meter_on
            || !self.idle()
            || self.play.is_some()
            || self.fatal.is_some()
            || tape.mode == Mode::Play
        {
            return None;
        }
        let key = (self.current()?.name.clone(), self.pick());
        let blocked = self
            .meter_block
            .as_ref()
            .is_some_and(|b| b.0 == self.generation && b.1 == key.0 && b.2 == key.1);
        (!blocked).then_some(key)
    }
    fn update_meter(&mut self, tape: &Tape) {
        let want = self.meter_wanted(tape);
        if want == self.meter.as_ref().map(|m| (m.1.clone(), m.2)) {
            return;
        }
        match (want, self.current().cloned()) {
            (Some((name, pick)), Some(source)) => {
                self.session += 1;
                // Replaces the previous meter stream, if any.
                self.pw.send(Cmd::Start(Box::new(pw::Start {
                    session: self.session,
                    source,
                    pick,
                    sink: None,
                    gain: self.in_gain.clone(),
                    tone: self.tones[0].clone(),
                })));
                self.meter = Some((self.session, name, pick));
            }
            _ => self.meter_off(),
        }
    }

    fn remember(&self) {
        let Some(name) = &self.chosen else { return };
        let pick = self.pick.map(|p| p.to_string()).unwrap_or_default();
        if let Some(dir) = self.saved_choice.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = glib::file_set_contents(&self.saved_choice, format!("{name}\n{pick}\n").as_bytes());
    }

    /// Capture is running.
    pub fn capturing(&self) -> bool {
        self.rec.as_ref().is_some_and(|r| r.capturing)
    }
    /// A recording exists, possibly still being written out.
    pub fn busy(&self) -> bool {
        self.rec.is_some()
    }

    /// Name of the file on the display: the one being recorded, else the
    /// one shown and played (as the user knows it, e.g. the MP3).
    pub fn file_label(&self) -> Option<String> {
        if let Some(r) = &self.rec {
            return Some(r.name.clone());
        }
        let t = self.take.as_ref()?;
        Some(t.source.file_name()?.to_string_lossy().into_owned())
    }
    /// The current file can be played, opened over or saved.
    pub fn idle(&self) -> bool {
        !self.busy() && self.loading.is_none() && self.saving.is_none()
    }
    pub fn can_play(&self) -> bool {
        self.take.is_some() && self.idle() && self.fatal.is_none()
    }
    pub fn playing(&self) -> bool {
        self.play.is_some()
    }

    pub fn play(&mut self, tape: &mut Tape) {
        if !self.can_play() {
            return;
        }
        tape.play();
        self.meter_off();
        self.restart(tape);
    }
    /// (Re)start the playback stream from the cursor.
    fn restart(&mut self, tape: &Tape) {
        let Some(take) = &self.take else { return };
        if tape.mode != Mode::Play {
            return;
        }
        self.session += 1;
        self.play = Some(self.session);
        self.pw.send(Cmd::Play(Box::new(pw::Play {
            session: self.session,
            path: take.path.clone(),
            segments: take.segments.clone(),
            from: take.frame(tape.pos),
            target: self.play_target.clone(),
            gains: self.out_gains.clone(),
            tone: self.tones[1].clone(),
        })));
    }
    pub fn pause(&mut self, tape: &mut Tape) {
        match tape.mode {
            Mode::Play => {
                self.silence();
                tape.mode = Mode::Pause;
            }
            Mode::Pause => self.play(tape),
            _ => {}
        }
    }
    pub fn toggle(&mut self, tape: &mut Tape) {
        match tape.mode {
            Mode::Play | Mode::Pause => self.pause(tape),
            Mode::Stop => self.play(tape),
            Mode::Rec => {}
        }
    }
    /// Rewind (−1) or fast forward (+1); playback stops, as on a deck.
    pub fn wind(&mut self, tape: &mut Tape, dir: i8) {
        if !self.busy() {
            self.silence();
            tape.wind(dir);
        }
    }
    /// STOP during playback: silence and back to the start.
    pub fn halt(&mut self, tape: &mut Tape) {
        self.silence();
        if matches!(tape.mode, Mode::Play | Mode::Pause) {
            tape.stop();
        }
    }
    fn silence(&mut self) {
        if self.play.take().is_some() {
            self.pw.send(Cmd::Halt);
        }
    }
    /// The cursor was moved by the user: keep playing from there.
    pub fn reseek(&mut self, tape: &Tape) {
        if self.play.is_some() {
            if tape.mode == Mode::Play {
                self.restart(tape);
            } else {
                self.silence();
            }
        }
    }

    /// Show and play a WAV file. Peaks are read on a worker thread.
    /// Nothing is being recorded or saved; a file still loading can be
    /// abandoned (it may hang on a stuck network folder).
    pub fn free(&self) -> bool {
        !self.busy() && self.saving.is_none()
    }

    /// Show and play an audio file: WAV directly, other formats (MP3,
    /// FLAC, Ogg…) through a decoded temporary WAV. Runs on a worker thread.
    pub fn open_file(&mut self, path: PathBuf, tape: &mut Tape) {
        if !self.free() {
            return;
        }
        self.halt(tape);
        self.cancel_loading();
        let (p, cache) = (path.clone(), self.cache.clone());
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let worker = std::thread::spawn(move || {
            if wav::Reader::open(&p).is_ok() {
                return wav::peaks(&p, RATE as u32).map(|(_, pk)| (p, false, pk));
            }
            let out = decode::to_wav(&p, &cache, &stop)?;
            match wav::peaks(&out, RATE as u32) {
                Ok((_, pk)) => Ok((out, true, pk)),
                Err(e) => {
                    let _ = std::fs::remove_file(&out);
                    Err(e)
                }
            }
        });
        self.notice = Some(Notice::Loading(path.clone()));
        self.loading = Some(Load {
            source: path,
            worker,
            cancel,
        });
    }
    /// Abandon a file still loading (it may hang on a stuck network folder).
    fn cancel_loading(&mut self) {
        if let Some(l) = self.loading.take() {
            l.cancel.store(true, Ordering::Relaxed);
        }
    }
    /// Replace the current take, removing our decoded copy of the old one.
    fn set_take(&mut self, take: Option<Take>) {
        if let Some(old) = self.take.take()
            && old.decoded
            && take.as_ref().is_none_or(|t| t.path != old.path)
        {
            let _ = std::fs::remove_file(&old.path);
        }
        self.take = take;
    }
    /// Remove the current take from the screen, and optionally move its
    /// file to the Trash (recoverable from there; never deleted outright).
    pub fn reset(&mut self, tape: &mut Tape, trash: bool) {
        if !self.free() {
            return;
        }
        self.halt(tape);
        self.cancel_loading();
        let Some(take) = self.take.clone() else {
            *tape = Tape::empty();
            return;
        };
        // The Trash gets the file the user knows, never our decoded copy.
        if trash
            && let Err(e) = gtk4::gio::prelude::FileExt::trash(
                &gtk4::gio::File::for_path(&take.source),
                gtk4::gio::Cancellable::NONE,
            )
        {
            // Keep everything as it was: nothing is lost.
            self.notice = Some(Notice::Error(format!("{}: {e}", take.source.display())));
            return;
        }
        self.set_take(None);
        *tape = Tape::empty();
        self.notice = Some(if trash {
            Notice::Trashed(take.source)
        } else {
            Notice::Cleared(take.source)
        });
    }
    /// Copy the current file under a new name; the original stays.
    /// Writes the edited version when there are cuts.
    pub fn save_as(&mut self, to: PathBuf) {
        let Some(take) = &self.take else { return };
        if !self.idle() {
            return;
        }
        let from = take.path.clone();
        let dest = to.clone();
        let all = take.segments.clone();
        let segments = take.edited().then(|| take.segments.clone());
        self.saving = Some((
            to,
            std::thread::spawn(move || {
                if is_mp3(&dest) {
                    return mp3::export(&from, &all, &dest);
                }
                match segments {
                    Some(s) => wav::export(&from, &s, &dest),
                    None => wav::copy(&from, &dest),
                }
            }),
        ));
    }

    /// The take has cuts that are not saved in any file.
    pub fn unsaved(&self) -> bool {
        self.take.as_ref().is_some_and(|t| t.edited() && !t.saved())
    }
    pub fn can_edit(&self, tape: &Tape) -> bool {
        self.take.is_some() && self.free() && self.loading.is_none() && tape.mode != Mode::Rec
    }
    /// Remove the selection (DELETE). Only what is played and saved
    /// changes: the recorded file stays whole until "Save as".
    pub fn cut(&mut self, tape: &mut Tape) {
        if !self.can_edit(tape) || tape.selection.is_empty() {
            return;
        }
        if tape.mode == Mode::Play {
            self.silence();
            tape.mode = Mode::Pause;
        }
        tape.wind = 0;
        let Some(take) = self.take.as_mut() else {
            return;
        };
        let (a, b) = (
            take.frame(tape.selection.start),
            take.frame(tape.selection.end),
        );
        take.undo.push(take.segments.clone());
        take.segments = wav::cut(&take.segments, a, b);
        tape.cut();
        self.notice = None;
    }
    pub fn undo(&mut self, tape: &mut Tape) {
        if !self.can_edit(tape) {
            return;
        }
        if tape.mode == Mode::Play {
            self.silence();
            tape.mode = Mode::Pause;
        }
        let Some(take) = self.take.as_mut() else {
            return;
        };
        if let Some(s) = take.undo.pop() {
            take.segments = s;
            tape.restore();
            self.notice = None;
        }
    }

    pub fn start(&mut self, tape: &mut Tape) {
        if !self.free() || self.fatal.is_some() {
            return;
        }
        // Abandon a file still loading: it must not replace the recording.
        self.cancel_loading();
        // From now on the screen shows the new recording, never the old file.
        self.set_take(None);
        // Never record while playing: "what you hear" would capture it.
        self.halt(tape);
        // The recording stream replaces the meter stream.
        self.meter = None;
        let Some(source) = self.current().cloned() else {
            self.notice = Some(Notice::NoSource);
            return;
        };
        let stamp = glib::DateTime::now_local()
            .and_then(|d| d.format("%Y-%m-%d %H-%M-%S"))
            .map(|s| s.to_string())
            .unwrap_or_else(|_| "recording".into());
        let (file, part) = match wav::create(&self.dir, &format!("{PREFIX}{stamp}")) {
            Ok(f) => f,
            Err(e) => {
                self.notice = Some(Notice::Failed(format!("{}: {e}", self.dir.display())));
                return;
            }
        };
        let name = part
            .file_name()
            .map(|n| n.to_string_lossy().trim_end_matches(".part").to_string())
            .unwrap_or_default();
        let (sink, rx) = sync_channel(QUEUE);
        let writer = wav::spawn(file, part, rx);
        self.session += 1;
        let pick = self.pick();
        self.pw.send(Cmd::Start(Box::new(pw::Start {
            session: self.session,
            source,
            pick,
            sink: Some(sink),
            gain: self.in_gain.clone(),
            tone: self.tones[0].clone(),
        })));
        *tape = Tape::empty();
        tape.mode = Mode::Rec;
        self.notice = None;
        self.rec = Some(Rec {
            session: self.session,
            writer,
            capturing: true,
            why: None,
            name,
        });
    }

    pub fn stop(&mut self, tape: &mut Tape) {
        if let Some(r) = self.rec.as_mut()
            && r.capturing
        {
            r.capturing = false;
            self.pw.send(Cmd::Stop);
        }
        if tape.mode == Mode::Rec {
            tape.stop();
        }
    }

    /// Handle PipeWire events and a finished writer.
    pub fn poll(&mut self, tape: &mut Tape) {
        let mut heard: Option<f32> = None;
        while let Ok(e) = self.pw.events.try_recv() {
            let session = self.rec.as_ref().map(|r| r.session);
            let meter = self.meter.as_ref().map(|m| m.0);
            let rate = self.take.as_ref();
            match e {
                Event::Peak(s, p) if Some(s) == meter => {
                    heard = Some(heard.unwrap_or(0.).max(p));
                }
                Event::Stopped(s, _) if Some(s) == meter => {
                    if let Some((_, name, pick)) = self.meter.take() {
                        self.meter_block = Some((self.generation, name, pick));
                    }
                }
                Event::Playing(s, frame) if Some(s) == self.play => {
                    if let (Some(t), Mode::Play) = (rate, tape.mode) {
                        tape.show(t.pos(frame));
                    }
                }
                Event::OutPeak(s, l, r) if Some(s) == self.play => {
                    let lv = &mut self.out_level;
                    lv[0] = lv[0].max(f64::from(l));
                    lv[1] = lv[1].max(f64::from(r));
                }
                Event::PlayEnded(s) if Some(s) == self.play => {
                    self.silence();
                    let end = tape.len();
                    tape.show(end);
                    tape.mode = Mode::Stop;
                }
                Event::PlayFailed(s, e) if Some(s) == self.play => {
                    self.halt(tape);
                    self.notice = Some(Notice::Error(e));
                }
                Event::Sources(v) => {
                    self.sources = v;
                    self.generation += 1;
                }
                Event::Default(d) => {
                    self.default = d;
                    self.generation += 1;
                }
                Event::SysMute(id, m) => {
                    self.sys_mute.insert(id, m);
                }
                Event::Started { .. } => {}
                Event::Peak(s, p) if Some(s) == session => {
                    let k = self.current().map_or(Kind::Input, |s| s.kind);
                    tape.push(f64::from(p), accent(k));
                }
                Event::Stopped(s, why) if Some(s) == session => {
                    // After the user's STOP, closing the stream also reports
                    // "unconnected": that is not a reason worth showing.
                    if let Some(r) = self.rec.as_mut().filter(|r| r.capturing) {
                        r.why.get_or_insert(why);
                    }
                    self.stop(tape);
                }
                Event::Fatal(msg) => {
                    self.meter = None;
                    self.fatal = Some(msg);
                    self.sources.clear();
                    self.generation += 1;
                    self.stop(tape);
                }
                _ => {}
            }
        }
        // The source may have changed: its own mute applies only off inputs.
        self.apply_in();
        if self.rec.as_ref().is_some_and(|r| r.writer.is_finished()) {
            self.finish(tape);
        }
        if self
            .loading
            .as_ref()
            .is_some_and(|l| l.worker.is_finished())
            && let Some(Load { source, worker, .. }) = self.loading.take()
        {
            let loaded = worker
                .join()
                .unwrap_or_else(|_| Err(io::Error::other("reader thread panicked")));
            let take = loaded.and_then(|(path, decoded, peaks)| {
                let mut t = Take::of(&path).inspect_err(|_| {
                    if decoded {
                        let _ = std::fs::remove_file(&path);
                    }
                })?;
                t.source = source.clone();
                t.decoded = decoded;
                Ok((t, peaks))
            });
            match take {
                Ok((take, peaks)) => {
                    tape.load(peaks.into_iter().map(f64::from).collect(), 1);
                    self.set_take(Some(take));
                    self.notice = Some(Notice::Opened(source));
                }
                Err(e) => self.notice = Some(Notice::Error(format!("{}: {e}", source.display()))),
            }
        }
        if self.saving.as_ref().is_some_and(|s| s.1.is_finished())
            && let Some((to, worker)) = self.saving.take()
        {
            let done = worker
                .join()
                .unwrap_or_else(|_| Err(io::Error::other("copy thread panicked")));
            self.notice = Some(match done {
                Ok(()) if is_mp3(&to) => {
                    // Lossy: keep playing and editing the WAV; the cuts
                    // count as saved.
                    if let Some(t) = self.take.as_mut() {
                        t.saved = Some(t.segments.clone());
                    }
                    Notice::SavedAs(to)
                }
                Ok(()) => {
                    // The new file holds the edit: it becomes the take.
                    if let Ok(t) = Take::of(&to) {
                        self.set_take(Some(t));
                        tape.undo.clear();
                    }
                    Notice::SavedAs(to)
                }
                Err(e) => Notice::Error(format!("{}: {e}", to.display())),
            });
        }
        self.update_meter(tape);
        tape.input = match (&self.meter, heard) {
            (None, _) => 0.,
            (Some(_), Some(p)) => f64::from(p),
            (Some(_), None) => tape.input * 0.7,
        };
    }

    fn finish(&mut self, tape: &mut Tape) {
        let Some(r) = self.rec.take() else { return };
        if r.capturing {
            // The writer ended on its own (disk error, size limit).
            self.pw.send(Cmd::Stop);
            if tape.mode == Mode::Rec {
                tape.stop();
            }
        }
        let why = r.why;
        self.notice = Some(match r.writer.join() {
            Ok(Ok(Some(saved))) => {
                self.set_take(Take::of(&saved.path).ok());
                Notice::Saved {
                    seconds: saved.seconds(),
                    full: saved.full,
                    why: why.filter(|_| !saved.full),
                    path: saved.path,
                }
            }
            Ok(Ok(None)) => Notice::Nothing(why),
            Ok(Err(e)) => Notice::Failed(e),
            Err(_) => Notice::Failed("writer thread panicked".into()),
        });
    }

    /// Stop and wait for the file to be complete, before the window closes.
    pub fn finish_blocking(&mut self, tape: &mut Tape) {
        self.stop(tape);
        self.halt(tape);
        if self.rec.is_some() {
            self.finish(tape);
        }
        if let Some((_, w)) = self.saving.take() {
            let _ = w.join();
        }
        self.cancel_loading();
        self.set_take(None);
    }
}

#[cfg(test)]
mod tests {
    //! Real PipeWire recordings. Run with `cargo test -- --ignored`: they need
    //! a running PipeWire, play a tone on the HDMI 3 output with `pw-play`
    //! (silent when nothing is connected there) and open the default input
    //! for half a second, deleting that file.
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn moves_the_old_folder() {
        let base = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/target/migrate-test"));
        let _ = std::fs::remove_dir_all(&base);
        let (old, new) = (base.join("Falco Recorder"), base.join("FalcoRecorder"));
        // Nothing to do without the old folder.
        std::fs::create_dir_all(&base).unwrap();
        assert_eq!(migrate(&old, &new).unwrap(), 0);
        assert!(!new.exists());
        // Only the old folder: renamed whole, files renamed.
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("Falco Recorder 2026-12-27 15-07-00.wav"), b"a").unwrap();
        std::fs::write(old.join("mine.wav"), b"b").unwrap();
        assert_eq!(migrate(&old, &new).unwrap(), 2);
        assert!(!old.exists());
        assert_eq!(
            std::fs::read(new.join("FalcoRecorder 2026-12-27 15-07-00.wav")).unwrap(),
            b"a"
        );
        assert_eq!(std::fs::read(new.join("mine.wav")).unwrap(), b"b");
        // Both folders: same names get a number, nothing is overwritten.
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("Falco Recorder 2026-12-27 15-07-00.wav"), b"c").unwrap();
        std::fs::write(old.join("notes.txt"), b"d").unwrap();
        std::fs::write(new.join("notes.txt"), b"e").unwrap();
        assert_eq!(migrate(&old, &new).unwrap(), 1);
        assert_eq!(
            std::fs::read(new.join("FalcoRecorder 2026-12-27 15-07-00.wav")).unwrap(),
            b"a"
        );
        assert_eq!(
            std::fs::read(new.join("FalcoRecorder 2026-12-27 15-07-00 (2).wav")).unwrap(),
            b"c"
        );
        // A file that cannot move keeps the old folder.
        assert_eq!(std::fs::read(old.join("notes.txt")).unwrap(), b"d");
        assert_eq!(std::fs::read(new.join("notes.txt")).unwrap(), b"e");
        // A recording in progress elsewhere (locked part): left alone.
        std::fs::remove_file(old.join("notes.txt")).unwrap();
        let part = old.join("Falco Recorder live.wav.part");
        let f = std::fs::File::create(&part).unwrap();
        f.lock().unwrap();
        assert_eq!(migrate(&old, &new).unwrap(), 0);
        assert!(part.exists());
        drop(f);
        std::fs::remove_file(&part).unwrap();
        // A link named like the old folder is never followed.
        std::fs::remove_dir(&old).unwrap();
        std::os::unix::fs::symlink(&new, &old).unwrap();
        assert_eq!(migrate(&old, &base.join("other")).unwrap(), 0);
        assert!(!base.join("other").exists());
    }

    #[test]
    fn level_curves() {
        assert_eq!(db_gain(0.), 1.);
        assert!((db_gain(6.) - 1.995).abs() < 0.01);
        assert!((db_gain(-20.) - 0.1).abs() < 1e-6);
        assert_eq!(db_gain(99.), db_gain(*IN_DB.end()), "clamped");
        assert_eq!(volume_gain(1.), 1.);
        assert_eq!(volume_gain(0.), 0.);
        assert!((volume_gain(0.5) - 0.125).abs() < 1e-6);
        assert_eq!(volume_gain(2.), 1.);
        let t = read_tones("play 3 -2.5 40 1\nrec x 6\n");
        assert_eq!([t[0].get(0), t[0].get(1), t[0].get(2)], [0., 6., 0.]);
        assert!(!t[0].bypassed());
        assert_eq!(
            [t[1].get(0), t[1].get(1), t[1].get(2)],
            [3., -2.5, eq::RANGE]
        );
        assert!(t[1].bypassed());
        let back = read_tones(&write_tones(&t));
        assert_eq!(write_tones(&back), write_tones(&t));
        assert_eq!(write_tones(&read_tones("")), "rec 0 0 0 0\nplay 0 0 0 0\n");
        assert_eq!(out_gains(1., 0., false), [1., 1.]);
        assert_eq!(out_gains(1., -1., false), [1., 0.], "left only");
        assert_eq!(out_gains(1., 0.5, false), [0.5, 1.]);
        assert_eq!(out_gains(1., 0.3, true), [0., 0.], "muted");
        assert_eq!(out_gains(0.5, 0., false), [0.125, 0.125]);
    }

    fn base() -> PathBuf {
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/target/live-test"))
    }
    fn wait(l: &mut Live, t: &mut Tape, secs: f64, done: impl Fn(&Live) -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while Instant::now() < end {
            l.poll(t);
            if done(l) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }
    /// Record `secs` from `index`, return the saved file and its peak.
    fn record(
        l: &mut Live,
        index: usize,
        pick: Option<u32>,
        secs: f64,
    ) -> (wav::Saved, f32, Vec<u8>) {
        let mut t = Tape::empty();
        l.choose(index);
        l.choose_channel(pick);
        l.start(&mut t);
        assert!(l.capturing(), "{:?}", l.notice);
        assert_eq!(l.take, None, "the previous file is not the current one");
        wait(l, &mut t, secs, |_| false);
        l.stop(&mut t);
        assert!(wait(l, &mut t, 5., |l| !l.busy()), "writer did not finish");
        let Some(Notice::Saved { path, why, .. }) = l.notice.clone() else {
            panic!("not saved: {:?}", l.notice)
        };
        assert_eq!(why, None);
        let b = std::fs::read(&path).unwrap();
        let ch = u16::from_le_bytes([b[22], b[23]]);
        let frames = (b.len() as u64 - 44) / (3 * u64::from(ch));
        let peak = b[44..]
            .as_chunks::<3>()
            .0
            .iter()
            .map(|s| (i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8) as f32 / 8_388_607.)
            .fold(0f32, |m, x| m.max(x.abs()));
        assert!(t.len() > 0, "no peaks reached the waveform");
        let rate = u32::from_le_bytes(b[24..28].try_into().unwrap());
        (
            wav::Saved {
                path,
                frames,
                rate,
                channels: ch,
                full: false,
            },
            peak,
            b,
        )
    }

    #[test]
    #[ignore = "needs PipeWire; plays a tone on HDMI 3 and opens the default input"]
    fn records_from_pipewire() {
        let dir = base();
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // A 6 s tone, left channel only, written with our own writer.
        let (f, part) = wav::create(&dir, "tone").unwrap();
        let (tx, rx) = std::sync::mpsc::sync_channel(4);
        let h = wav::spawn(f, part, rx);
        tx.send(wav::Msg::Format {
            rate: 48000,
            channels: 2,
        })
        .unwrap();
        let tone: Vec<f32> = (0..48000 * 6)
            .flat_map(|i| {
                [
                    0.5 * (i as f32 * 440. * std::f32::consts::TAU / 48000.).sin(),
                    0.,
                ]
            })
            .collect();
        tx.send(wav::Msg::Samples(tone)).unwrap();
        drop(tx);
        let tone = h.join().unwrap().unwrap().unwrap().path;
        let rec = dir.join("rec");
        let mut l = Live::with_config(rec.clone(), dir.join("choice"));
        let mut t = Tape::empty();
        assert!(
            wait(&mut l, &mut t, 3., |l| !l.sources.is_empty()),
            "no sources"
        );
        let hdmi = l
            .sources
            .iter()
            .find(|s| s.kind == Kind::Monitor && s.name.contains("HDMI3"))
            .expect("HDMI 3 output")
            .clone();
        let mut player = std::process::Command::new("pw-play")
            .arg("--target")
            .arg(&hdmi.name)
            .arg(&tone)
            .spawn()
            .unwrap();
        let found = wait(&mut l, &mut t, 3., |l| {
            l.sources
                .iter()
                .any(|s| s.kind == Kind::App && s.label.contains("pw-play"))
        });
        assert!(found, "pw-play stream not listed: {:?}", l.sources);
        let app = l
            .sources
            .iter()
            .position(|s| s.kind == Kind::App && s.label.contains("pw-play"))
            .unwrap();
        // Level before REC: the meter follows the chosen source and
        // channel, and writes nothing.
        let mon = l.sources.iter().position(|s| s.name == hdmi.name).unwrap();
        let files = || std::fs::read_dir(&rec).map_or(0, |d| d.count());
        let before = files();
        l.choose(mon);
        l.choose_channel(Some(0));
        let mut level = 0f64;
        let end = Instant::now() + Duration::from_millis(700);
        while Instant::now() < end {
            l.poll(&mut t);
            level = level.max(t.level());
            std::thread::sleep(Duration::from_millis(20));
        }
        println!("meter on the left channel before REC: {level:.3}");
        assert!(l.metering() && level > 0.3, "meter level {level}");
        l.choose_channel(Some(1));
        wait(&mut l, &mut t, 0.4, |_| false);
        assert!(t.level() < 0.01, "right channel is silent: {}", t.level());
        l.set_meter(false);
        wait(&mut l, &mut t, 0.1, |_| false);
        assert!(!l.metering() && t.level() == 0.);
        assert_eq!(std::fs::read_to_string(dir.join("meter")).unwrap(), "off\n");
        l.set_meter(true);
        assert_eq!(files(), before, "the meter wrote files");

        let (saved, peak, _) = record(&mut l, app, None, 1.0);
        println!("app: {saved:?} peak {peak}");
        assert_eq!(saved.channels, 2);
        assert!(saved.frames > 20_000, "frames {}", saved.frames);
        assert!(peak > 0.3, "tone not captured, peak {peak}");

        // Monitor of the same output, right channel only: silent, mono.
        let mon = l.sources.iter().position(|s| s.name == hdmi.name).unwrap();
        let (saved, peak, _) = record(&mut l, mon, Some(1), 0.8);
        println!("monitor right: {saved:?} peak {peak}");
        assert_eq!(saved.channels, 1);
        assert!(saved.frames > 10_000);
        assert!(peak < 0.01, "right channel should be silent, peak {peak}");
        // And the left channel carries the tone.
        let (saved, peak, _) = record(&mut l, mon, Some(0), 0.8);
        println!("monitor left: {saved:?} peak {peak}");
        assert!(peak > 0.3, "left channel peak {peak}");
        // The application disappears while it is being recorded: the
        // partial file must be kept, with the reason.
        let app = l
            .sources
            .iter()
            .position(|s| s.kind == Kind::App && s.label.contains("pw-play"))
            .unwrap();
        let mut t = Tape::empty();
        l.choose(app);
        l.choose_channel(None);
        l.start(&mut t);
        wait(&mut l, &mut t, 0.6, |_| false);
        let _ = player.kill();
        let _ = player.wait();
        assert!(
            wait(&mut l, &mut t, 5., |l| !l.busy()),
            "did not stop on disconnect"
        );
        let Some(Notice::Saved {
            path, why, seconds, ..
        }) = l.notice.clone()
        else {
            panic!("partial take lost: {:?}", l.notice)
        };
        println!(
            "disconnected: {} after {seconds:.2} s, {why:?}",
            path.display()
        );
        assert_eq!(why, Some(Stop::Disconnected));
        assert!(seconds > 0.3);
        assert_eq!(t.mode, Mode::Stop);

        // Playback: play the tone recording on HDMI 3 while a second
        // Recorder records that output, so the audio itself is checked.
        let tone_take = Take::of(&tone).unwrap();
        let mut t = Tape::empty();
        l.open_file(tone.clone(), &mut t);
        assert!(wait(&mut l, &mut t, 5., |l| l.idle()), "file not loaded");
        assert_eq!(l.take.as_ref(), Some(&tone_take), "{:?}", l.notice);
        assert_eq!(t.len(), 150, "6 s of peaks at 25/s");
        // DELETE on a selection: seconds 1–3 go, undo brings them back,
        // and the cut is what gets played below.
        t.select(25, 75);
        l.cut(&mut t);
        assert_eq!(t.len(), 100);
        let take = l.take.clone().unwrap();
        assert_eq!(take.segments, vec![(0, 48000), (144_000, 288_000)]);
        assert!(l.unsaved());
        l.undo(&mut t);
        assert_eq!((t.len(), l.unsaved()), (150, false));
        t.select(25, 75);
        l.cut(&mut t);
        t.seek(0);
        l.play_target = Some(hdmi.name.clone());
        // Levels are kept between runs; bad values fall back safely.
        l.set_in_db(6.5);
        l.set_out_vol(0.4);
        {
            let again = Live::with_config(dir.join("rec3"), dir.join("choice"));
            assert_eq!((again.in_db, again.out_vol), (6.5, 0.4));
            std::fs::write(dir.join("levels"), "NaN 7").unwrap();
            let bad = Live::with_config(dir.join("rec3"), dir.join("choice"));
            assert_eq!((bad.in_db, bad.out_vol), (0., 1.));
        }
        l.set_in_db(0.);
        l.set_out_vol(1.);
        // START while playing: back to 0, playback goes on from there.
        l.play(&mut t);
        wait(&mut l, &mut t, 0.8, |_| false);
        assert!(t.pos >= 10, "playing: {}", t.pos);
        t.seek(0);
        l.reseek(&t);
        assert_eq!((t.pos, t.mode), (0, Mode::Play));
        wait(&mut l, &mut t, 0.5, |_| false);
        assert!(l.playing() && t.mode == Mode::Play, "playback interrupted");
        assert!((3..20).contains(&t.pos), "not from the start: {}", t.pos);
        // Output meter: the tone (left channel only) shows on the left.
        let mut seen = [0f64; 2];
        let until = Instant::now() + Duration::from_millis(400);
        while Instant::now() < until {
            l.poll(&mut t);
            let m = l.out_meter();
            seen = [seen[0].max(m[0]), seen[1].max(m[1])];
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(seen[0] > 0.3 && seen[1] < 0.05, "output meter {seen:?}");
        // Mute on the fly: the meter falls, playback goes on.
        l.set_out_mute(true);
        let until = Instant::now() + Duration::from_millis(600);
        let mut last = [1f64; 2];
        while Instant::now() < until {
            l.poll(&mut t);
            last = l.out_meter();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(last[0] < 0.01, "muted output still heard: {last:?}");
        assert!(l.playing() && t.mode == Mode::Play);
        l.set_out_mute(false);
        l.halt(&mut t);
        t.seek(0);
        let mut l2 = Live::with_config(dir.join("rec2"), dir.join("choice2"));
        let mut t2 = Tape::empty();
        assert!(wait(&mut l2, &mut t2, 3., |l| !l.sources.is_empty()));
        let mon = l2.sources.iter().position(|s| s.name == hdmi.name).unwrap();
        l2.choose(mon);
        l2.start(&mut t2);
        wait(&mut l2, &mut t2, 0.3, |_| false);
        l.play(&mut t);
        assert_eq!(t.mode, Mode::Play);
        wait(&mut l, &mut t, 0.8, |_| false);
        let mid = t.pos;
        assert!((10..40).contains(&mid), "position after 0.8 s: {mid}");
        // Pause keeps the position, resume continues from it.
        l.pause(&mut t);
        assert_eq!(t.mode, Mode::Pause);
        wait(&mut l, &mut t, 0.4, |_| false);
        assert!(
            t.pos.abs_diff(mid) <= 3,
            "moved while paused: {} -> {}",
            mid,
            t.pos
        );
        let end = Instant::now() + Duration::from_secs(9);
        l.play(&mut t);
        while Instant::now() < end && (l.playing() || t.mode == Mode::Play) {
            l.poll(&mut t);
            l2.poll(&mut t2);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            (t.mode, t.pos),
            (Mode::Stop, t.len()),
            "playback did not end"
        );
        l2.stop(&mut t2);
        assert!(wait(&mut l2, &mut t2, 5., |l| !l.busy()));
        let Some(Notice::Saved { path, seconds, .. }) = l2.notice.clone() else {
            panic!("{:?}", l2.notice)
        };
        let (_, peaks) = wav::peaks(&path, 25).unwrap();
        let loud = peaks.iter().filter(|&&p| p > 0.4).count();
        println!("played back: {seconds:.2} s captured, {loud} loud frames of 1/25 s");
        assert!(
            (90..=110).contains(&loud),
            "about 4 s of tone expected after the cut, got {loud} frames"
        );

        // Save as MP3 with cuts: the edited 4 s; the take stays the WAV,
        // with its cuts, which now count as saved.
        assert!(l.unsaved());
        let as_mp3 = dir.join("take.MP3");
        let before = l.take.clone().unwrap();
        l.save_as(as_mp3.clone());
        assert!(wait(&mut l, &mut t, 10., |l| l.idle()));
        assert_eq!(l.notice, Some(Notice::SavedAs(as_mp3.clone())));
        let take = l.take.clone().unwrap();
        assert_eq!(
            (&take.path, &take.segments),
            (&before.path, &before.segments)
        );
        assert!(!l.unsaved(), "cuts saved in the MP3");
        let cancel = Arc::new(AtomicBool::new(false));
        let back = decode::to_wav(&as_mp3, &dir.join("back"), &cancel).unwrap();
        let frames = wav::Reader::open(&back).unwrap().info.frames;
        assert!(
            frames.abs_diff(192_000) < 2400,
            "{frames} frames in the MP3"
        );
        // A further cut is unsaved again.
        t.selection = 0..10;
        l.cut(&mut t);
        assert!(l.unsaved());
        l.undo(&mut t);

        // Save as with cuts: the edited 4 s under the new name, which
        // becomes the take; the recorded file stays whole.
        let named = dir.join("named take.wav");
        l.save_as(named.clone());
        assert!(wait(&mut l, &mut t, 5., |l| l.idle()));
        assert_eq!(l.notice, Some(Notice::SavedAs(named.clone())));
        assert_eq!(wav::Reader::open(&named).unwrap().info.frames, 192_000);
        assert_eq!(wav::Reader::open(&tone).unwrap().info.frames, 288_000);
        assert_eq!(l.take.as_ref().map(|t| t.path.clone()), Some(named.clone()));
        assert!(!l.unsaved() && t.undo.is_empty());
        // Without cuts, Save as is an exact copy.
        let copy = dir.join("copy.wav");
        l.save_as(copy.clone());
        assert!(wait(&mut l, &mut t, 5., |l| l.idle()));
        assert_eq!(
            std::fs::read(&copy).unwrap(),
            std::fs::read(&named).unwrap()
        );
        // New track: empty screen, files untouched.
        l.reset(&mut t, false);
        assert!(l.take.is_none() && t.len() == 0 && copy.exists());

        // An MP3 (made with ffmpeg when installed): decoded into the cache,
        // shown with its own name, the copy removed when no longer shown.
        let mp3 = dir.join("tone.mp3");
        let made = std::process::Command::new("ffmpeg")
            .args(["-y", "-loglevel", "quiet", "-i"])
            .arg(&tone)
            .arg(&mp3)
            .status()
            .is_ok_and(|s| s.success());
        if made {
            l.open_file(mp3.clone(), &mut t);
            assert!(wait(&mut l, &mut t, 10., |l| l.idle()), "mp3 not loaded");
            let take = l.take.clone().expect("mp3 opened");
            assert!(take.decoded && take.source == mp3, "{take:?}");
            assert!(take.path.starts_with(dir.join("decoded")));
            assert!(t.len().abs_diff(150) <= 2, "{} peaks", t.len());
            l.reset(&mut t, false);
            assert!(!take.path.exists(), "decoded copy removed");
            assert!(mp3.exists(), "the MP3 stays");
        } else {
            println!("ffmpeg not available: MP3 opening not tested");
        }

        // Default input: just check that audio arrives, then delete it.
        let default = l.default.clone().expect("default input");
        let mic = l.sources.iter().position(|s| s.name == default).unwrap();
        let (saved, _, _) = record(&mut l, mic, None, 0.5);
        println!(
            "default input: {} frames, {} ch",
            saved.frames, saved.channels
        );
        assert!(saved.frames > 5_000);
        std::fs::remove_file(&saved.path).unwrap();
        assert!(
            !std::fs::read_dir(&rec)
                .unwrap()
                .any(|e| { e.unwrap().path().to_string_lossy().ends_with(wav::PART) })
        );
    }

    /// Child half of `recovers_after_a_crash`: record, then die without
    /// closing the file.
    #[test]
    #[ignore = "needs PipeWire and wpctl; mutes a non-default input for about a second, then restores it"]
    fn input_mute_is_the_system_mute() {
        let dir = base().join("sysmute");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut l = Live::with_config(dir.join("rec"), dir.join("choice"));
        let mut t = Tape::empty();
        assert!(wait(&mut l, &mut t, 3., |l| !l.sources.is_empty()));
        // Not the default input, so the user's microphone is left alone.
        let Some(i) = l
            .sources
            .iter()
            .position(|s| s.kind == Kind::Input && Some(&s.name) != l.default.as_ref())
        else {
            eprintln!("no second input: skipped");
            return;
        };
        l.choose(i);
        assert!(wait(&mut l, &mut t, 2., |l| l.system_input().is_some()));
        let id = l.system_input().unwrap();
        let wpctl = |on: bool| {
            std::process::Command::new("wpctl")
                .args(["set-mute", &id.to_string(), if on { "1" } else { "0" }])
                .status()
                .unwrap();
        };
        struct Restore<F: Fn(bool)>(F, bool);
        impl<F: Fn(bool)> Drop for Restore<F> {
            fn drop(&mut self) {
                (self.0)(self.1)
            }
        }
        let was = l.source_muted();
        let _restore = Restore(wpctl, was);
        let system = |id: u32| {
            let o = std::process::Command::new("wpctl")
                .args(["get-volume", &id.to_string()])
                .output()
                .unwrap();
            String::from_utf8_lossy(&o.stdout).contains("MUTED")
        };
        // From the Recorder to the system.
        l.set_in_mute(!was);
        assert_eq!(l.source_muted(), !was);
        assert!(
            wait(&mut l, &mut t, 2., |_| system(id) == !was),
            "system mute not set"
        );
        assert_eq!(
            l.in_gain.get(),
            db_gain(l.in_db),
            "no second mute in the Recorder"
        );
        // From the system to the Recorder.
        wpctl(was);
        assert!(
            wait(&mut l, &mut t, 2., |l| l.source_muted() == was),
            "change not seen"
        );
    }

    #[test]
    #[ignore = "helper process for recovers_after_a_crash"]
    fn crash_child() {
        let Ok(dir) = std::env::var("FALCO_CRASH_DIR") else {
            return;
        };
        let dir = PathBuf::from(dir);
        let mut l = Live::with_config(dir.join("rec"), dir.join("choice"));
        let mut t = Tape::empty();
        assert!(wait(&mut l, &mut t, 3., |l| !l.sources.is_empty()));
        let i = l
            .sources
            .iter()
            .position(|s| s.kind == Kind::Monitor)
            .unwrap();
        l.choose(i);
        l.start(&mut t);
        wait(&mut l, &mut t, 2.5, |_| false);
        std::process::abort();
    }

    #[test]
    #[ignore = "needs PipeWire; records 2.5 s of an output monitor in a child that aborts"]
    fn recovers_after_a_crash() {
        let dir = base().join("crash");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "live::tests::crash_child",
                "--nocapture",
            ])
            .env("FALCO_CRASH_DIR", &dir)
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(!status.success(), "the child should have aborted");
        let parts: Vec<_> = std::fs::read_dir(dir.join("rec"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert!(
            parts
                .iter()
                .all(|p| p.to_string_lossy().ends_with(wav::PART)),
            "{parts:?}"
        );
        let l = Live::with_config(dir.join("rec"), dir.join("choice"));
        let Some(Notice::Recovered(files)) = &l.notice else {
            panic!("nothing recovered: {:?}", l.notice)
        };
        let b = std::fs::read(&files[0]).unwrap();
        let data = u32::from_le_bytes(b[40..44].try_into().unwrap()) as usize;
        let seconds = data as f64 / (48000. * 6.);
        println!("recovered {} with {seconds:.2} s", files[0].display());
        assert_eq!(data + 44, b.len(), "header matches the file");
        assert!(seconds > 1.5, "only {seconds} s recovered");
        assert!(files[0].to_string_lossy().ends_with("(recovered).wav"));
    }
}
