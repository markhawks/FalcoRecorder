# <img src="packaging/io.github.markhawks.FalcoRecorder.svg" width="64" alt="" align="absmiddle"> FalcoRecorder

A light audio recorder for Linux, made to sit next to
[FalcoMixer](https://github.com/markhawks/FalcoMixer). It records one
PipeWire source at a time — a microphone or audio interface input, what you
hear on an output, or a single application — into WAV. It also plays and
trims audio files and saves them as WAV or MP3.

**Fedora 45 · 0.2.0 Beta 3**
[How to use FalcoRecorder](HOWTO.md) · [Documentazione italiana](README.it.md)

![FalcoRecorder with a file open](docs/screenshot.png)

[Demo with simulated audio](docs/demo.png)

## Install

Download the RPM from the [Releases page](https://github.com/markhawks/FalcoRecorder/releases)
and install it with dnf. The package requires `falcomixer`: install it first from
the [FalcoMixer releases](https://github.com/markhawks/FalcoMixer/releases).

```bash
sudo dnf install ./falcorecorder-0.2.0-*.fc45.x86_64.rpm
```

Start **FalcoRecorder** from the applications menu, or run `falcorecorder`.
Right-click the launcher for **Open Demo** (simulated audio, nothing is recorded).
Audio files can be opened with **Open with → FalcoRecorder** in Files.

## What it does

- **Record** from PipeWire. Choose an input, *What you hear* (the monitor of
  an output) or one application. Record all of its channels, or a single
  channel as mono. The system's default input is selected first, then your
  last choice.
- **Safe files.** Recordings are 24-bit WAV, saved automatically in
  `~/Music/FalcoRecorder` and never overwritten (the old `Falco Recorder` folder is moved there on the
  first start). While recording, the file is
  kept as `.wav.part` with its header updated every second. If the source
  disappears, the disk is too slow or the program crashes, the audio already
  captured is kept, and it is recovered on the next start.
- **Level before REC.** The meter shows the chosen source before you record.
  You can turn it off with **LEVEL**.
- **Recording level, playback volume and balance.** **IN** sets the gain of what you
  record, from −30 to +20 dB. **OUT** sets the Recorder's playback volume, with **BAL**ance, a stereo
  L/R output meter and mute buttons for both. The mute of an input is the
  system mute, in step with GNOME.
  Both belong to the Recorder: the device volume stays with GNOME or
  FalcoMixer.
- **Tone controls.** Bass, middle and treble (±12 dB) for recording and for
  playback, in a panel you can hide. Recording tone goes into the file;
  playback tone changes only what you hear.
- **Top bar icon**, as in FalcoMixer: click to bring the window back.
- **Tape deck controls.** START, REW, REC, PLAY, PAUSE, STOP and FF. A cassette
  turns while playing or winding, and REC blinks while recording.
- **Open audio files.** WAV, MP3, FLAC, Ogg Vorbis, M4A/AAC, ALAC, AIFF and
  MKV/WebM audio. Compressed files are decoded into a temporary WAV. The file
  you open is never changed.
- **Cut and undo** without touching the recorded file. Select a region and
  press Delete, or press Ctrl+Z to undo. *Save as* writes the edited version.
- **Save as WAV or MP3.** Give the name a `.mp3` ending to save as MP3
  (variable bit rate, about 190 kbit/s).
- **Navigate the take.** Zoom with the mouse wheel and use the overview or the
  scroll bar to move. The right-click menu has every command.
- English or Italian interface. By default it follows FalcoMixer's language.

Real recording and playback go through PipeWire only. Audio files are
decoded with [Symphonia](https://github.com/pdeljanov/Symphonia). MP3 files
are encoded with [LAME](https://lame.sourceforge.io/), which is built into
the program.

## Not there yet

- Choice of the playback output. Playback uses the system's default output.
- Listening to the source live while recording.
- Integration with FalcoMixer, such as shared channel list and controls.
  Today the Recorder talks only to PipeWire. A D-Bus contract is
  [proposed](docs/SVILUPPO.it.md#contratto-proposto-da-approvare-prima-di-modificare-mixer)
  but not implemented.
- Recording with FalcoMixer's effects. The Recorder takes inputs before
  the Mixer; to record what the Mixer plays, choose *What you hear* on its
  output.
- Recording several sources at once, and multitrack editing.

This is a beta: please report problems in
[Issues](https://github.com/markhawks/FalcoRecorder/issues).

## Build from source

```bash
sudo dnf install rust cargo gcc gtk4-devel pipewire-devel clang-libs pkgconf-pkg-config
cargo run --locked              # real recording
cargo run --locked -- --demo    # simulated audio
cargo run --locked -- --list    # list the sources PipeWire offers
```

GTK 4.10 or newer is required. To build the RPM yourself:

```bash
sudo dnf install rpm-build desktop-file-utils
packaging/build-rpm.sh          # output in target/rpmbuild/RPMS
```

Tests: `cargo test`. With PipeWire running, `cargo test -- --ignored` also
records and plays real audio. These tests play a tone on an output for a
few seconds, so lower the volume first.

## License

AGPL-3.0-or-later, the same as FalcoMixer. The stylesheet and falcon artwork
in `assets/falcomixer/` come from FalcoMixer (AGPL-3.0-or-later); see
[their README](assets/falcomixer/README.md). Bundled libraries keep their own
licenses: Symphonia (MPL-2.0), LAME through `mp3lame-sys` (LGPL), and the Rust
crates listed in `Cargo.lock` (MIT, Apache-2.0 and similar). The RPM installs
the full source, with every dependency, in `/usr/share/falcorecorder/source`.
