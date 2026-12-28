//! PipeWire side of live recording, on its own thread.
//!
//! The thread watches the registry for recordable nodes (hardware inputs,
//! sink monitors, application playback streams) and the default source, and
//! runs at most one capture stream. The GTK side talks to it with `Cmd`
//! messages and receives `Event`s; audio goes straight to the WAV writer.
use crate::wav;
use pipewire as pw;
use pw::{properties::properties, spa, stream::StreamState, types::ObjectType};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::Rc,
    sync::mpsc::{self, SyncSender, TrySendError},
};

/// Node name and application name of Recorder's own streams.
pub const APP_NAME: &str = "FalcoRecorder";
pub const APP_ID: &str = "io.github.markhawks.FalcoRecorder";
const NODE_PREFIX: &str = "falcorecorder";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// Microphones and sound card inputs.
    Input,
    /// Everything played on an output ("what you hear").
    Monitor,
    /// One application's playback.
    App,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub id: u32,
    pub serial: String,
    /// `node.name`: the stable key, remembered between sessions.
    pub name: String,
    pub label: String,
    pub kind: Kind,
    pub channels: u32,
}

/// A gain shared with the PipeWire thread, changed while a stream runs.
pub struct Gain(std::sync::atomic::AtomicU32);

impl Gain {
    pub fn new(g: f32) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Gain(std::sync::atomic::AtomicU32::new(g.to_bits())))
    }
    pub fn set(&self, g: f32) {
        self.0
            .store(g.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(std::sync::atomic::Ordering::Relaxed))
    }
}

pub struct Start {
    /// Tags this capture's events, so late events of a previous one are ignored.
    pub session: u32,
    pub source: Source,
    /// Record only this channel (0-based) as mono.
    pub pick: Option<u32>,
    /// Writer of the samples; `None` only measures the level (the meter
    /// shown before REC), and nothing is written anywhere.
    pub sink: Option<SyncSender<wav::Msg>>,
    /// Recording level: applied to what is measured and written.
    pub gain: std::sync::Arc<Gain>,
    /// Recording tone controls, after the level: also in the file.
    pub tone: std::sync::Arc<crate::eq::Tone>,
}

pub struct Play {
    pub session: u32,
    pub path: std::path::PathBuf,
    /// Parts of the file to play (what is left after cuts).
    pub segments: wav::Segments,
    /// First frame to play, on the edited timeline.
    pub from: u64,
    /// Output `node.name`; `None` is the default output.
    pub target: Option<String>,
    /// Output gains, left and right (volume, balance and mute together).
    /// Channels of the file alternate left, right; a mono file plays on both.
    pub gains: [std::sync::Arc<Gain>; 2],
    /// Playback tone controls: what is heard only.
    pub tone: std::sync::Arc<crate::eq::Tone>,
}

pub enum Cmd {
    Start(Box<Start>),
    Stop,
    /// Play a WAV file on the default output.
    Play(Box<Play>),
    /// Stop playback.
    Halt,
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stop {
    /// The source disappeared or the link broke.
    Disconnected,
    /// The writer could not keep up.
    Overflow,
    /// The writer ended (disk error or size limit).
    WriterGone,
    Error(String),
}

#[derive(Debug, PartialEq)]
pub enum Event {
    Sources(Vec<Source>),
    Default(Option<String>),
    /// System mute of an input node (the one GNOME and the keyboard key
    /// switch), read from the node's `Props`.
    SysMute(u32, bool),
    Started {
        session: u32,
        rate: u32,
        channels: u32,
    },
    /// Peak of the recorded channels over one display frame (1/25 s).
    Peak(u32, f32),
    Stopped(u32, Stop),
    /// Frames of the file handed to PipeWire so far (the playing position).
    Playing(u32, u64),
    /// Playback reached the end of the file.
    PlayEnded(u32),
    /// Output peaks of what is heard, left and right, about 25 times a second.
    OutPeak(u32, f32, f32),
    PlayFailed(u32, String),
    /// PipeWire is unreachable or the connection was lost.
    Fatal(String),
}

pub struct Handle {
    pub cmd: pw::channel::Sender<Cmd>,
    pub events: mpsc::Receiver<Event>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Handle {
    pub fn send(&self, c: Cmd) {
        let _ = self.cmd.send(c);
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = self.cmd.send(Cmd::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

pub fn spawn() -> Handle {
    let (cmd, rx) = pw::channel::channel::<Cmd>();
    let (tx, events) = mpsc::channel();
    let thread = std::thread::Builder::new()
        .name("falcorecorder-pipewire".into())
        .spawn(move || {
            if let Err(e) = run(rx, tx.clone()) {
                let _ = tx.send(Event::Fatal(e.to_string()));
            }
        })
        .expect("cannot start the PipeWire thread");
    Handle {
        cmd,
        events,
        thread: Some(thread),
    }
}

#[derive(Default)]
struct Node {
    serial: String,
    name: String,
    class: String,
    description: String,
    app: String,
    media: String,
    channels: Option<u32>,
}

struct Capture {
    target: u32,
    session: u32,
    _stream: pw::stream::StreamRc,
    _listener: pw::stream::StreamListener<Data>,
}

#[derive(Default)]
struct State {
    nodes: BTreeMap<u32, Node>,
    /// Output port id -> (owning node, is a sink monitor port).
    ports: BTreeMap<u32, (u32, bool)>,
    published: Vec<Source>,
    /// Input nodes watched for their system mute.
    watched: BTreeMap<u32, (pw::node::Node, pw::node::NodeListener)>,
    metadata: Vec<(pw::metadata::Metadata, pw::metadata::MetadataListener)>,
    capture: Option<Capture>,
    playback: Option<Playback>,
}

/// What a node offers for recording, if anything.
fn source(id: u32, n: &Node, ports: &BTreeMap<u32, (u32, bool)>) -> Option<Source> {
    let kind = match n.class.as_str() {
        "Audio/Source" | "Audio/Source/Virtual" | "Audio/Duplex" => Kind::Input,
        "Audio/Sink" => Kind::Monitor,
        "Stream/Output/Audio" => Kind::App,
        _ => return None,
    };
    if n.name.starts_with(NODE_PREFIX) || n.app == APP_NAME || n.serial.is_empty() {
        return None;
    }
    // Sinks are recorded from their monitor ports, everything else from
    // its plain outputs.
    let monitor = kind == Kind::Monitor;
    let counted = ports.values().filter(|&&p| p == (id, monitor)).count() as u32;
    let channels = if counted > 0 {
        counted
    } else {
        n.channels.unwrap_or(2)
    };
    let label = match kind {
        Kind::App => {
            let app = if n.app.is_empty() { &n.name } else { &n.app };
            if n.media.is_empty() || n.media == *app {
                app.clone()
            } else {
                format!("{app} · {}", n.media)
            }
        }
        _ if !n.description.is_empty() => n.description.clone(),
        _ => n.name.clone(),
    };
    Some(Source {
        id,
        serial: n.serial.clone(),
        name: n.name.clone(),
        label,
        kind,
        channels,
    })
}

/// The `mute` of a `Props` object, if it has one.
pub fn props_mute(bytes: &[u8]) -> Option<bool> {
    use spa::pod::{Value, deserialize::PodDeserializer};
    let (_, Value::Object(o)) = PodDeserializer::deserialize_any_from(bytes).ok()? else {
        return None;
    };
    o.properties
        .iter()
        .find(|p| p.key == spa::sys::SPA_PROP_mute)
        .and_then(|p| match p.value {
            Value::Bool(b) => Some(b),
            _ => None,
        })
}

fn sources(s: &State) -> Vec<Source> {
    let mut v: Vec<Source> = s
        .nodes
        .iter()
        .filter_map(|(&id, n)| source(id, n, &s.ports))
        .collect();
    v.sort_by(|a, b| (a.kind, &a.label, a.id).cmp(&(b.kind, &b.label, b.id)));
    v
}

fn publish(s: &mut State, tx: &mpsc::Sender<Event>) {
    let v = sources(s);
    if v != s.published {
        s.published = v.clone();
        let _ = tx.send(Event::Sources(v));
    }
}

/// `{"name":"alsa_input..."}` -> `alsa_input...`
pub fn default_name(json: &str) -> Option<String> {
    let rest = json.split_once("\"name\"")?.1;
    let rest = rest.split_once(':')?.1.trim_start().strip_prefix('"')?;
    Some(rest.split_once('"')?.0.to_string())
}

/// Per-stream data used by the capture callbacks.
struct Data {
    session: u32,
    format: spa::param::audio::AudioInfoRaw,
    pick: Option<u32>,
    sink: Option<SyncSender<wav::Msg>>,
    events: mpsc::Sender<Event>,
    per_peak: u32,
    frames: u32,
    peak: f32,
    failed: bool,
    /// Samples gathered for the writer, sent about every 50 ms: the queue
    /// then holds seconds of audio whatever the PipeWire buffer size.
    pending: Vec<f32>,
    batch: usize,
    gain: std::sync::Arc<Gain>,
    tone: std::sync::Arc<crate::eq::Tone>,
    /// Made once the rate is known.
    eq: Option<crate::eq::Eq>,
}

/// Writer messages per second of audio.
const BATCHES: u32 = 20;

impl Drop for Data {
    fn drop(&mut self) {
        // The last few milliseconds when the stream closes.
        if let Some(sink) = &self.sink
            && !self.pending.is_empty()
        {
            let _ = sink.try_send(wav::Msg::Samples(std::mem::take(&mut self.pending)));
        }
    }
}

impl Data {
    fn fail(&mut self, why: Stop) {
        if !self.failed {
            self.failed = true;
            self.sink = None;
            let _ = self.events.send(Event::Stopped(self.session, why));
        }
    }
    fn samples(&mut self, raw: &[u8]) {
        let ch = self.format.channels().max(1) as usize;
        let all = raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b));
        let mut out: Vec<f32> = match self.pick {
            Some(c) => all.skip((c as usize).min(ch - 1)).step_by(ch).collect(),
            None => all.collect(),
        };
        let width = if self.pick.is_some() { 1 } else { ch };
        let g = self.gain.get();
        if g != 1. {
            out.iter_mut().for_each(|x| *x *= g);
        }
        let rate = self.format.rate();
        if rate > 0 {
            let eq = self
                .eq
                .get_or_insert_with(|| crate::eq::Eq::new(self.tone.clone(), rate));
            eq.run(&mut out, width);
        }
        for x in &mut out {
            *x = x.clamp(-1., 1.);
        }
        for frame in out.chunks(width) {
            let p = frame.iter().fold(0f32, |m, x| m.max(x.abs()));
            self.peak = self.peak.max(p);
            self.frames += 1;
            if self.frames >= self.per_peak {
                let _ = self.events.send(Event::Peak(self.session, self.peak));
                self.frames = 0;
                self.peak = 0.;
            }
        }
        let Some(sink) = &self.sink else { return };
        self.pending.extend_from_slice(&out);
        if self.pending.len() < self.batch {
            return;
        }
        let out = std::mem::replace(&mut self.pending, Vec::with_capacity(self.batch * 2));
        match sink.try_send(wav::Msg::Samples(out)) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => self.fail(Stop::Overflow),
            Err(TrySendError::Disconnected(_)) => self.fail(Stop::WriterGone),
        }
    }
}

fn start(
    core: &pw::core::CoreRc,
    s: &Start,
    tx: &mpsc::Sender<Event>,
) -> Result<Capture, pw::Error> {
    let src = &s.source;
    let mut props = properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::MEDIA_ROLE => "Production",
        *pw::keys::APP_NAME => APP_NAME,
        *pw::keys::APP_ID => APP_ID,
        *pw::keys::NODE_NAME => format!(
            "{NODE_PREFIX}-{}",
            if s.sink.is_some() { "capture" } else { "meter" }
        ),
        *pw::keys::NODE_DESCRIPTION => APP_NAME,
        *pw::keys::MEDIA_NAME => format!("{APP_NAME} · {}", src.label),
        "target.object" => src.serial.clone(),
        // Stop instead of silently moving to another source.
        "node.dont-reconnect" => "true",
    };
    if src.kind == Kind::Monitor {
        props.insert("stream.capture.sink", "true");
    }
    let stream = pw::stream::StreamRc::new(core.clone(), APP_NAME, props)?;
    let data = Data {
        session: s.session,
        format: Default::default(),
        pick: s.pick,
        sink: s.sink.clone(),
        events: tx.clone(),
        per_peak: 48000 / crate::demo::RATE as u32,
        frames: 0,
        peak: 0.,
        failed: false,
        pending: vec![],
        batch: 0,
        gain: s.gain.clone(),
        tone: s.tone.clone(),
        eq: None,
    };
    let listener = stream
        .add_local_listener_with_user_data(data)
        .param_changed(|_, d, id, param| {
            let Some(param) = param else { return };
            if id != spa::param::ParamType::Format.as_raw() || d.format.parse(param).is_err() {
                return;
            }
            let (rate, ch) = (d.format.rate(), d.format.channels());
            d.per_peak = (rate / crate::demo::RATE as u32).max(1);
            let width = if d.pick.is_some() { 1 } else { ch };
            d.batch = ((rate / BATCHES).max(1) * width) as usize;
            if let Some(sink) = &d.sink
                && sink
                    .send(wav::Msg::Format {
                        rate,
                        channels: width as u16,
                    })
                    .is_err()
            {
                d.fail(Stop::WriterGone);
                return;
            }
            let _ = d.events.send(Event::Started {
                session: d.session,
                rate,
                channels: ch,
            });
        })
        .state_changed(|_, d, old, new| match new {
            StreamState::Error(e) => d.fail(Stop::Error(e)),
            StreamState::Unconnected if old != StreamState::Connecting => {
                d.fail(Stop::Disconnected)
            }
            _ => {}
        })
        .process(|stream, d| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            if d.failed || d.format.channels() == 0 {
                return;
            }
            let Some(data) = buffer.datas_mut().first_mut() else {
                return;
            };
            let (offset, size) = (data.chunk().offset() as usize, data.chunk().size() as usize);
            if let Some(bytes) = data.data()
                && let Some(raw) = bytes.get(offset..offset + size)
            {
                d.samples(raw);
            }
        })
        .register()?;

    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::F32LE);
    // Native rate; native channel count so single inputs can be picked.
    info.set_channels(src.channels);
    let obj = spa::pod::Object {
        type_: spa::utils::SpaTypes::ObjectParamFormat.as_raw(),
        id: spa::param::ParamType::EnumFormat.as_raw(),
        properties: info.into(),
    };
    let bytes = spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(obj),
    )
    .map_err(|_| pw::Error::CreationFailed)?
    .0
    .into_inner();
    let mut params = [spa::pod::Pod::from_bytes(&bytes).ok_or(pw::Error::CreationFailed)?];
    stream.connect(
        spa::utils::Direction::Input,
        None,
        pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
        &mut params,
    )?;
    Ok(Capture {
        target: src.id,
        session: s.session,
        _stream: stream,
        _listener: listener,
    })
}

struct Playback {
    _stream: pw::stream::StreamRc,
    _listener: pw::stream::StreamListener<PlayData>,
}

struct PlayData {
    session: u32,
    reader: wav::Edited,
    events: mpsc::Sender<Event>,
    frame: u64,
    buf: Vec<f32>,
    done: bool,
    gains: [std::sync::Arc<Gain>; 2],
    /// Channels sent to PipeWire: the file's, or 2 for a mono file.
    out_ch: usize,
    out: Vec<f32>,
    per_peak: usize,
    counted: usize,
    peaks: [f32; 2],
    eq: crate::eq::Eq,
}

impl PlayData {
    /// Fill `out` with interleaved f32 bytes; returns the bytes written.
    fn fill(&mut self, out: &mut [u8], requested: usize) -> usize {
        let ch = usize::from(self.reader.info().channels);
        let oc = self.out_ch;
        let stride = 4 * oc;
        let mut frames = out.len() / stride;
        if requested > 0 {
            frames = frames.min(requested);
        }
        if frames == 0 {
            // A buffer too small for one frame says nothing about the end.
            return 0;
        }
        self.buf.resize(frames * ch, 0.);
        let got = if self.done {
            0
        } else {
            match self.reader.read(&mut self.buf) {
                Ok(n) => n,
                Err(e) => {
                    self.done = true;
                    let _ = self
                        .events
                        .send(Event::PlayFailed(self.session, e.to_string()));
                    0
                }
            }
        };
        // Silence after the end, until the GTK side stops the stream.
        self.buf[got * ch..].fill(0.);
        self.eq.run(&mut self.buf[..got * ch], ch);
        let g = [self.gains[0].get(), self.gains[1].get()];
        self.out.clear();
        for f in self.buf.chunks_exact(ch) {
            if ch == 1 {
                self.out.extend([f[0] * g[0], f[0] * g[1]]);
            } else {
                self.out
                    .extend(f.iter().enumerate().map(|(i, x)| x * g[i % 2]));
            }
        }
        for (o, x) in out.as_chunks_mut::<4>().0.iter_mut().zip(&self.out) {
            *o = x.to_le_bytes();
        }
        // What is heard, per side, for the output meter.
        for f in self.out.chunks_exact(oc).take(got) {
            for (i, x) in f.iter().enumerate() {
                let p = &mut self.peaks[i % 2];
                *p = p.max(x.abs());
            }
            self.counted += 1;
            if self.counted >= self.per_peak {
                let _ =
                    self.events
                        .send(Event::OutPeak(self.session, self.peaks[0], self.peaks[1]));
                self.counted = 0;
                self.peaks = [0.; 2];
            }
        }
        self.frame += got as u64;
        if got > 0 {
            let _ = self.events.send(Event::Playing(self.session, self.frame));
        } else if !self.done {
            self.done = true;
            let _ = self.events.send(Event::PlayEnded(self.session));
        }
        frames * stride
    }
}

fn play(core: &pw::core::CoreRc, p: &Play, tx: &mpsc::Sender<Event>) -> Result<Playback, String> {
    let mut reader = wav::Edited::open(&p.path, &p.segments).map_err(|e| e.to_string())?;
    reader.seek(p.from).map_err(|e| e.to_string())?;
    let (rate, channels) = (reader.info().rate, reader.info().channels);
    let title = p.path.file_name().map_or_else(
        || APP_NAME.to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let mut props = properties! {
        *pw::keys::MEDIA_TYPE => "Audio",
        *pw::keys::MEDIA_CATEGORY => "Playback",
        *pw::keys::MEDIA_ROLE => "Music",
        *pw::keys::APP_NAME => APP_NAME,
        *pw::keys::APP_ID => APP_ID,
        *pw::keys::NODE_NAME => format!("{NODE_PREFIX}-playback"),
        *pw::keys::NODE_DESCRIPTION => APP_NAME,
        *pw::keys::MEDIA_NAME => title,
    };
    if let Some(t) = &p.target {
        props.insert("target.object", t.clone());
    }
    let err = |e: pw::Error| e.to_string();
    let stream = pw::stream::StreamRc::new(core.clone(), APP_NAME, props).map_err(err)?;
    let data = PlayData {
        session: p.session,
        frame: p.from.min(reader.frames()),
        reader,
        events: tx.clone(),
        buf: vec![],
        done: false,
        gains: p.gains.clone(),
        out_ch: usize::from(channels).max(2),
        out: vec![],
        per_peak: (rate / crate::demo::RATE as u32).max(1) as usize,
        counted: 0,
        peaks: [0.; 2],
        eq: crate::eq::Eq::new(p.tone.clone(), rate),
    };
    let listener = stream
        .add_local_listener_with_user_data(data)
        .state_changed(|_, d, _, new| {
            if let StreamState::Error(e) = new {
                d.done = true;
                let _ = d.events.send(Event::PlayFailed(d.session, e));
            }
        })
        .process(|stream, d| {
            let Some(mut buffer) = stream.dequeue_buffer() else {
                return;
            };
            let requested = buffer.requested() as usize;
            let Some(data) = buffer.datas_mut().first_mut() else {
                return;
            };
            let ch = d.out_ch as i32;
            let written = match data.data() {
                Some(out) => d.fill(out, requested),
                None => return,
            };
            let chunk = data.chunk_mut();
            *chunk.offset_mut() = 0;
            *chunk.stride_mut() = 4 * ch;
            *chunk.size_mut() = written as u32;
        })
        .register()
        .map_err(err)?;

    let mut info = spa::param::audio::AudioInfoRaw::new();
    info.set_format(spa::param::audio::AudioFormat::F32LE);
    info.set_rate(rate);
    // A mono file plays on both sides, so balance and the stereo meter work.
    let channels = channels.max(2);
    info.set_channels(u32::from(channels));
    let mut position = [0u32; spa::sys::SPA_AUDIO_MAX_CHANNELS as usize];
    match channels {
        2 => {
            position[0] = spa::sys::SPA_AUDIO_CHANNEL_FL;
            position[1] = spa::sys::SPA_AUDIO_CHANNEL_FR;
        }
        _ => {
            for (i, p) in position.iter_mut().take(usize::from(channels)).enumerate() {
                *p = spa::sys::SPA_AUDIO_CHANNEL_AUX0 + i as u32;
            }
        }
    }
    info.set_position(position);
    let obj = spa::pod::Object {
        type_: spa::utils::SpaTypes::ObjectParamFormat.as_raw(),
        id: spa::param::ParamType::EnumFormat.as_raw(),
        properties: info.into(),
    };
    let bytes = spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(obj),
    )
    .map_err(|_| "cannot build the audio format".to_string())?
    .0
    .into_inner();
    let mut params = [spa::pod::Pod::from_bytes(&bytes).ok_or("invalid audio format")?];
    stream
        .connect(
            spa::utils::Direction::Output,
            None,
            pw::stream::StreamFlags::AUTOCONNECT | pw::stream::StreamFlags::MAP_BUFFERS,
            &mut params,
        )
        .map_err(err)?;
    Ok(Playback {
        _stream: stream,
        _listener: listener,
    })
}

fn run(rx: pw::channel::Receiver<Cmd>, tx: mpsc::Sender<Event>) -> Result<(), pw::Error> {
    pw::init();
    let mainloop = pw::main_loop::MainLoopRc::new(None)?;
    let context = pw::context::ContextRc::new(&mainloop, None)?;
    let core = context.connect_rc(None)?;
    let registry = core.get_registry_rc()?;
    let state = Rc::new(RefCell::new(State::default()));

    let (ml, t) = (mainloop.downgrade(), tx.clone());
    let _core_listener = core
        .add_listener_local()
        .error(move |id, _seq, _res, message| {
            if id == 0 {
                let _ = t.send(Event::Fatal(message.to_string()));
                if let Some(ml) = ml.upgrade() {
                    ml.quit();
                }
            }
        })
        .register();

    let (st, t, reg) = (state.clone(), tx.clone(), registry.downgrade());
    let (st2, t2) = (state.clone(), tx.clone());
    let _registry_listener = registry
        .add_listener_local()
        .global(move |obj| {
            let Some(props) = obj.props else { return };
            let get = |k: &str| props.get(k).unwrap_or_default().to_string();
            let mut s = st.borrow_mut();
            match obj.type_ {
                ObjectType::Node => {
                    let input = matches!(
                        props.get("media.class"),
                        Some("Audio/Source" | "Audio/Source/Virtual" | "Audio/Duplex")
                    );
                    if input
                        && let Some(reg) = reg.upgrade()
                        && let Ok(node) = reg.bind::<pw::node::Node, _>(obj)
                    {
                        let (t, id) = (t.clone(), obj.id);
                        let listener = node
                            .add_listener_local()
                            .param(move |_, kind, _, _, pod| {
                                if kind == spa::param::ParamType::Props
                                    && let Some(m) = pod.and_then(|p| props_mute(p.as_bytes()))
                                {
                                    let _ = t.send(Event::SysMute(id, m));
                                }
                            })
                            .register();
                        node.subscribe_params(&[spa::param::ParamType::Props]);
                        s.watched.insert(obj.id, (node, listener));
                    }
                    s.nodes.insert(
                        obj.id,
                        Node {
                            serial: get("object.serial"),
                            name: get("node.name"),
                            class: get("media.class"),
                            description: get("node.description"),
                            app: get("application.name"),
                            media: get("media.name"),
                            channels: props.get("audio.channels").and_then(|c| c.parse().ok()),
                        },
                    );
                }
                ObjectType::Port => {
                    if props.get("port.direction") == Some("out")
                        && let Some(node) = props.get("node.id").and_then(|n| n.parse().ok())
                    {
                        let monitor = props.get("port.monitor") == Some("true");
                        s.ports.insert(obj.id, (node, monitor));
                    }
                }
                ObjectType::Metadata if props.get("metadata.name") == Some("default") => {
                    let Some(reg) = reg.upgrade() else { return };
                    let Ok(meta) = reg.bind::<pw::metadata::Metadata, _>(obj) else {
                        return;
                    };
                    let t = t.clone();
                    let listener = meta
                        .add_listener_local()
                        .property(move |_, key, _, value| {
                            if key == Some("default.audio.source") {
                                let _ = t.send(Event::Default(value.and_then(default_name)));
                            }
                            0
                        })
                        .register();
                    s.metadata.push((meta, listener));
                    return;
                }
                _ => return,
            }
            publish(&mut s, &t);
        })
        .global_remove(move |id| {
            let mut s = st2.borrow_mut();
            if let Some(c) = s.capture.as_ref().filter(|c| c.target == id) {
                let _ = t2.send(Event::Stopped(c.session, Stop::Disconnected));
                s.capture = None;
            }
            let watched = s.watched.remove(&id);
            let known = s.nodes.remove(&id).is_some() || s.ports.remove(&id).is_some();
            if known {
                publish(&mut s, &t2);
            }
            // The proxy goes away outside the borrow.
            drop(s);
            drop(watched);
        })
        .register();

    let (st, t, ml, c) = (
        state.clone(),
        tx.clone(),
        mainloop.downgrade(),
        core.clone(),
    );
    let _commands = rx.attach(mainloop.loop_(), move |cmd| {
        // Old streams are taken out and dropped outside the borrow, since
        // destroying a stream can run its callbacks.
        match cmd {
            Cmd::Start(s) => {
                let old = st.borrow_mut().capture.take();
                drop(old);
                match start(&c, &s, &t) {
                    Ok(capture) => st.borrow_mut().capture = Some(capture),
                    Err(e) => {
                        let _ = t.send(Event::Stopped(s.session, Stop::Error(e.to_string())));
                    }
                }
            }
            Cmd::Stop => {
                let old = st.borrow_mut().capture.take();
                drop(old);
            }
            Cmd::Play(p) => {
                let old = st.borrow_mut().playback.take();
                drop(old);
                match play(&c, &p, &t) {
                    Ok(pb) => st.borrow_mut().playback = Some(pb),
                    Err(e) => {
                        let _ = t.send(Event::PlayFailed(p.session, e));
                    }
                }
            }
            Cmd::Halt => {
                let old = st.borrow_mut().playback.take();
                drop(old);
            }
            Cmd::Quit => {
                if let Some(ml) = ml.upgrade() {
                    ml.quit()
                }
            }
        }
    });

    mainloop.run();
    // Close the streams (and the writer's channel) before leaving the thread.
    let (capture, playback) = {
        let mut s = state.borrow_mut();
        (s.capture.take(), s.playback.take())
    };
    drop((capture, playback));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(class: &str, name: &str) -> Node {
        Node {
            serial: "42".into(),
            name: name.into(),
            class: class.into(),
            description: format!("{name} desc"),
            channels: Some(2),
            ..Node::default()
        }
    }
    #[test]
    fn classifies_and_excludes_own_streams() {
        let ports = BTreeMap::new();
        assert_eq!(
            source(1, &node("Audio/Source", "mic"), &ports)
                .unwrap()
                .kind,
            Kind::Input
        );
        assert_eq!(
            source(1, &node("Audio/Sink", "phones"), &ports)
                .unwrap()
                .kind,
            Kind::Monitor
        );
        assert!(source(1, &node("Stream/Input/Audio", "rec"), &ports).is_none());
        assert!(source(1, &node("Video/Source", "cam"), &ports).is_none());
        assert!(
            source(
                1,
                &node("Stream/Output/Audio", "falcorecorder-playback"),
                &ports
            )
            .is_none()
        );
        let mut own = node("Stream/Output/Audio", "x");
        own.app = APP_NAME.into();
        assert!(source(1, &own, &ports).is_none());
    }
    #[test]
    fn app_channels_come_from_ports() {
        let mut n = node("Stream/Output/Audio", "Chromium");
        n.channels = None;
        n.app = "Chromium".into();
        n.media = "Playback".into();
        let ports = BTreeMap::from([(10, (7, false)), (11, (7, false)), (12, (8, false))]);
        let s = source(7, &n, &ports).unwrap();
        assert_eq!((s.channels, s.label.as_str()), (2, "Chromium · Playback"));
    }
    #[test]
    fn sinks_count_monitor_ports() {
        let mut n = node("Audio/Sink", "phones");
        n.channels = None;
        let ports = BTreeMap::from([(1, (5, true)), (2, (5, true)), (3, (6, false))]);
        assert_eq!(source(5, &n, &ports).unwrap().channels, 2);
    }
    #[test]
    fn parses_default_source() {
        assert_eq!(
            default_name(r#"{ "name": "alsa_input.usb-M-Audio" }"#).as_deref(),
            Some("alsa_input.usb-M-Audio")
        );
        assert_eq!(default_name("{}"), None);
    }
    #[test]
    fn reads_the_mute_of_props() {
        use spa::pod::{Object, Property, PropertyFlags, Value, serialize::PodSerializer};
        let props = |v: Vec<Property>| {
            let o = Value::Object(Object {
                type_: spa::sys::SPA_TYPE_OBJECT_Props,
                id: spa::sys::SPA_PARAM_Props,
                properties: v,
            });
            PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &o)
                .unwrap()
                .0
                .into_inner()
        };
        let prop = |key, value| Property {
            key,
            flags: PropertyFlags::empty(),
            value,
        };
        let soft = prop(spa::sys::SPA_PROP_softMute, Value::Bool(false));
        let on = props(vec![
            soft.clone(),
            prop(spa::sys::SPA_PROP_mute, Value::Bool(true)),
        ]);
        assert_eq!(props_mute(&on), Some(true));
        let off = props(vec![prop(spa::sys::SPA_PROP_mute, Value::Bool(false))]);
        assert_eq!(props_mute(&off), Some(false));
        assert_eq!(
            props_mute(&props(vec![soft])),
            None,
            "softMute is not the mute"
        );
        assert_eq!(props_mute(b"junk"), None);
    }

    #[test]
    fn playback_is_stereo_with_balance_and_meter() {
        let dir =
            std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/target/play-test"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // Mono, 8 frames of 0.5 at 1000 Hz: 40 frames per meter reading.
        let path = dir.join("mono.wav");
        let mut b = wav::float_header(1000, 1, 8 * 4).to_vec();
        for _ in 0..8 {
            b.extend(0.5f32.to_le_bytes());
        }
        std::fs::write(&path, b).unwrap();
        let (events, ev_rx) = mpsc::channel();
        let gains = [Gain::new(1.), Gain::new(0.5)];
        let mut d = PlayData {
            session: 7,
            reader: wav::Edited::open(&path, &[(0, 8)]).unwrap(),
            events,
            frame: 0,
            buf: vec![],
            done: false,
            gains: gains.clone(),
            out_ch: 2,
            out: vec![],
            per_peak: 4,
            counted: 0,
            peaks: [0.; 2],
            eq: crate::eq::Eq::new(crate::eq::Tone::new([0.; 3], false), 1000),
        };
        let mut out = vec![0u8; 4 * 2 * 4];
        assert_eq!(d.fill(&mut out, 0), 32, "4 stereo frames");
        let got: Vec<f32> = out
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        assert_eq!(got, [0.5, 0.25, 0.5, 0.25, 0.5, 0.25, 0.5, 0.25]);
        let peaks: Vec<_> = ev_rx
            .try_iter()
            .filter_map(|e| match e {
                Event::OutPeak(7, l, r) => Some((l, r)),
                _ => None,
            })
            .collect();
        assert_eq!(peaks, [(0.5, 0.25)]);
        // Muted on the fly: silence, playback goes on.
        gains[0].set(0.);
        gains[1].set(0.);
        d.fill(&mut out, 0);
        assert!(out.iter().all(|&b| b == 0));
        assert_eq!(d.frame, 8, "still playing");
    }

    #[test]
    fn recording_level_scales_and_clips() {
        let (sink, wav_rx) = mpsc::sync_channel(4);
        let (events, ev_rx) = mpsc::channel();
        let gain = Gain::new(2.);
        let mut d = Data {
            session: 1,
            format: Default::default(),
            pick: None,
            sink: Some(sink),
            events,
            per_peak: 3,
            frames: 0,
            peak: 0.,
            failed: false,
            pending: vec![],
            batch: 3,
            gain: gain.clone(),
            tone: crate::eq::Tone::new([0.; 3], false),
            eq: None,
        };
        d.format.set_channels(1);
        let raw = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        d.samples(&raw(&[0.1, -0.3, 0.8]));
        let Ok(wav::Msg::Samples(s)) = wav_rx.try_recv() else {
            panic!()
        };
        assert_eq!(s, [0.2, -0.6, 1.0], "doubled, clipped at full scale");
        assert!(matches!(ev_rx.try_recv(), Ok(Event::Peak(1, p)) if p == 1.));
        // Changed while the stream runs.
        gain.set(0.5);
        d.samples(&raw(&[0.4, 0.4, 0.4]));
        let Ok(wav::Msg::Samples(s)) = wav_rx.try_recv() else {
            panic!()
        };
        assert_eq!(s, [0.2, 0.2, 0.2]);
        // Recording tone controls change what is written, while it runs.
        d.format.set_rate(48000);
        d.tone.set(1, -12.);
        d.samples(&raw(&[0.4, -0.4, 0.4]));
        let Ok(wav::Msg::Samples(s)) = wav_rx.try_recv() else {
            panic!()
        };
        assert!(
            s != [0.2, -0.2, 0.2] && s.iter().all(|x| x.abs() <= 1.),
            "{s:?}"
        );
    }

    #[test]
    fn picks_one_channel_and_reports_peaks() {
        let (sink, wav_rx) = mpsc::sync_channel(4);
        let (events, ev_rx) = mpsc::channel();
        let mut d = Data {
            session: 3,
            format: Default::default(),
            pick: Some(1),
            sink: Some(sink),
            events,
            per_peak: 2,
            frames: 0,
            peak: 0.,
            failed: false,
            pending: vec![],
            batch: 2,
            gain: Gain::new(1.),
            tone: crate::eq::Tone::new([0.; 3], false),
            eq: None,
        };
        d.format.set_channels(2);
        let raw: Vec<u8> = [0.1f32, -0.9, 0.2, 0.3]
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect();
        d.samples(&raw);
        match wav_rx.try_recv().unwrap() {
            wav::Msg::Samples(s) => assert_eq!(s, vec![-0.9, 0.3]),
            _ => panic!("expected samples"),
        }
        assert_eq!(ev_rx.try_recv().unwrap(), Event::Peak(3, 0.9));
        // A full writer queue stops the capture once.
        let (sink, _keep) = mpsc::sync_channel(0);
        d.sink = Some(sink);
        d.samples(&raw);
        d.samples(&raw);
        let stops: Vec<_> = ev_rx
            .try_iter()
            .filter(|e| matches!(e, Event::Stopped(..)))
            .collect();
        assert_eq!(stops, vec![Event::Stopped(3, Stop::Overflow)]);
    }

    #[test]
    fn batches_samples_and_flushes_on_close() {
        let (sink, wav_rx) = mpsc::sync_channel(8);
        let (events, _ev) = mpsc::channel();
        let mut d = Data {
            session: 1,
            format: Default::default(),
            pick: None,
            sink: Some(sink),
            events,
            per_peak: 100,
            frames: 0,
            peak: 0.,
            failed: false,
            pending: vec![],
            batch: 6,
            gain: Gain::new(1.),
            tone: crate::eq::Tone::new([0.; 3], false),
            eq: None,
        };
        d.format.set_channels(2);
        let raw: Vec<u8> = [0.1f32, 0.2, 0.3, 0.4]
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect();
        d.samples(&raw);
        assert!(wav_rx.try_recv().is_err(), "held until the batch is full");
        d.samples(&raw);
        d.samples(&raw);
        let first = wav_rx.try_recv().unwrap();
        assert!(matches!(first, wav::Msg::Samples(ref s) if s.len() == 8));
        drop(d);
        let last = wav_rx.try_recv().unwrap();
        assert!(matches!(last, wav::Msg::Samples(ref s) if s.len() == 4));
    }
}
