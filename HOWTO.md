# How to use FalcoRecorder

[Overview and install](README.md) · [Guida in italiano](HOWTO.it.md)

![FalcoRecorder](docs/screenshot.png)

The window has three panels at the top: the **counter** (state, position,
length, zoom and the file name), the **cassette**, and the **source panel**
(source, channels, level meter, IN and OUT sliders). The waveform is below them, then the
transport, view and edit keys.

## Record

1. Choose the source in the source panel. The list has three groups:
   - **Input**: microphones and audio interface inputs;
   - **What you hear**: everything that plays on an output (its monitor);
   - **App**: what one application plays, for example a browser tab or a
     music player.

   Hover over an entry to see its full name. The first time, the system's
   default input is selected. After that, your last choice is remembered.
   If that source is not connected, the default input is used and the
   status bar says so.
2. Choose the channels: **All** records every channel of the source in one
   WAV. **Channel N** records only that input as mono, for example input 1
   of a two-input interface.
3. Check the level on the meter. It shows the source before you record.
   Peaks should stay below the red area. The number is the peak in dBFS.
   Turn **LEVEL** off if you don't want the source to stay open while you
   are not recording. While it is on, GNOME shows the microphone in use.
   Adjust **IN**, the recording level, if the source is too quiet or too
   loud. It goes from −30 to +20 dB, and a double click resets it to 0 dB.
   The meter and the file follow it, also during a recording. Too much
   gain clips at full scale. To change the device volume itself, use
   GNOME's sound settings or FalcoMixer.
4. Press **REC** (or **R**). REC blinks and the waveform grows.
5. Press **STOP** (or **R** or **Esc**). The file is complete and named
   `FalcoRecorder YYYY-MM-DD HH-MM-SS.wav` in `Music/FalcoRecorder`.
   The ♫ button in the top bar opens that folder.

Use `falcorecorder --dir FOLDER` to record into another folder.
`falcorecorder --list` prints every source PipeWire offers.

### If something goes wrong

- **The source is unplugged during a recording**: the recording stops,
  and what was captured is saved, with the reason in the status bar.
- **The disk is full or too slow, or the file reaches 4 GB** (the WAV
  limit, about 4 hours of stereo at 48 kHz): the recording stops and the
  file is kept.
- **The program or the computer crashes**: the partial file
  `….wav.part` is turned into `… (recovered).wav` on the next start.
- **You close the window while recording**: the file is finished first.
- **Logout or `kill`**: the file is closed in the same way as when you
  close the window.

## Play

- **PLAY** / **PAUSE** (Space) and **STOP** (Esc) play the take on the
  system's default output.
- **OUT** sets the playback volume of the Recorder only. A double click
  resets it to 100%. It changes neither the recording nor saved files.
- **BAL** balances playback between left and right (double click: centre).
  A mono file plays on both sides.
- The **L/R meter** under OUT shows what you hear, after volume, balance and
  mute.
- The **mute buttons** next to IN and OUT act at once. A muted source
  records silence and the recording goes on. Muted playback goes on without
  being heard.
- When the source is an **input** (a microphone or a sound card), its mute
  button is the system mute, the same as GNOME's and the keyboard key. It
  works both ways: muting it in the Recorder silences the input for every
  application, calls included, and muting it in GNOME turns the button red.
  The system keeps this mute. For *What you hear* and for applications the
  mute is the Recorder's own and is not kept when you close the program.
  The OUT mute is always the Recorder's own.
- **START** (Home) goes back to the beginning. While playing, playback
  carries on from the start without stopping.
- **REW** / **FF** (Shift+←/→) wind at 8× speed. Press the same key again
  or **STOP** to stop where you are.
- Click the waveform to move the cursor, also while playing. ←/→ move by
  one second, Home/End go to the start or end.
- REC always stops playback first, so *What you hear* never records the
  Recorder itself.

## Open an audio file

Press the **Open** button (open folder icon). You can also run
`falcorecorder FILE`, or use **Open with → FalcoRecorder** in Files.
Supported files: WAV (PCM 16/24/32-bit or float), MP3, FLAC, Ogg Vorbis,
M4A/AAC, ALAC, AIFF, MKV/WebM audio.

Compressed files are converted into a temporary WAV in
`~/.cache/falcorecorder/decoded`, which is removed when the file is no
longer shown. **The file you open is never changed.**

## Select, cut and undo

- **Drag** on the waveform to select. **Shift+click** extends the selection.
- **CUT** (Delete or Ctrl+X) removes the selection. **UNDO** (Ctrl+Z) brings
  it back, one step at a time.
- Cuts are not destructive. The recorded file stays whole, and what you
  hear and see is the edited version. **Save as** writes it to a new file.
- With unsaved cuts, **New track**, **Reset** and closing the window ask
  before discarding them.

## Save as WAV or MP3

Press **Save as** (download arrow icon). The proposed name ends in `.wav`:

- keep `.wav` for a lossless copy in the same format as the source;
- change it to `.mp3` for an MP3 file (variable bit rate, quality V2, about
  190 kbit/s, with an exact length for players). Takes with more than two
  channels are mixed to stereo. Sample rates above 48 kHz are converted.

The original file is never overwritten unless you choose its name and
confirm. After saving a WAV, the new file becomes the current take. After
saving an MP3, playback and editing continue on the WAV, so a later save
loses no quality.

## Navigate the waveform

- **Mouse wheel** over the waveform zooms around the pointer.
  **Shift+wheel** scrolls. **+** / **−** and the ZOOM keys zoom around the
  cursor or the selection.
- The **overview** strip under the waveform shows the whole take: click or
  drag it to jump.
- The **scroll bar** at the bottom moves through the whole take at any
  zoom. Its handle is the part on screen.
- **Right-click** the waveform for a menu with every transport, view and
  edit command.

## New track and Reset

- **New track** (top bar, Ctrl+N) clears the screen and leaves the file in
  its folder.
- **RESET** asks whether to **Clear** the take (the file stays) or **Move to
  Trash** (the file can still be restored from the Trash). FalcoRecorder
  never deletes a file outright.

## Keyboard

| Key | Action |
| --- | --- |
| R | Record / stop recording |
| Space | Play / pause |
| Esc | Stop |
| Shift+← / Shift+→ | Rewind / fast forward |
| ← / → | Move one second |
| Home / End | Start (playback goes on) / end |
| + / − | Zoom in / out |
| Delete, Ctrl+X | Cut the selection |
| Ctrl+Z | Undo |
| Ctrl+N | New track |

## Tone controls

The panel under the counter has two sets of knobs, **EQ REC** and
**EQ PLAY**: **BASS** (100 Hz), **MID** (1 kHz) and **TREBLE** (8 kHz), each
from −12 to +12 dB.

- Drag a knob up or down, or use the mouse wheel or the arrow keys. A
  double click returns it to 0.
- **ON** switches a set on or off without losing its settings; **FLAT**
  puts its three bands back to 0 dB.
- **EQ REC** goes into the recorded file and cannot be taken out afterwards.
  The level meter shows the result.
- **EQ PLAY** changes only what you hear, not the file or what Save As
  writes.
- Hide the panel with its **×**, with **EQ** at the top or in **Settings**.
  Its settings stay in effect while it is hidden. The settings and whether
  the panel is shown are kept when you close the program.

## Top bar icon

While FalcoRecorder is open its icon is in the top bar, as with FalcoMixer.
A click brings the window to the front; the menu has **Show FalcoRecorder**
and **Quit**. Quit closes the program as the window's close button does: a
recording is finished properly and unsaved cuts are asked about. On GNOME
the icon needs the AppIndicator extension, which Fedora has on by default.

## Language

The gear button opens the settings: **Auto · FalcoMixer** (the default)
follows FalcoMixer's language, or choose English or Italiano. For one
session only, use `falcorecorder --lang it` or `--lang en`.

## Demo

`falcorecorder --demo`, or **Open Demo** from the launcher, shows the
interface with **simulated audio**. Nothing is recorded or saved.

## Command line

```
falcorecorder [--dir FOLDER] [--lang en|it] [--size WIDTHxHEIGHT] [FILE]
falcorecorder --demo
falcorecorder --list
```

## Troubleshooting

- **The microphone icon stays on in the top bar**: FalcoRecorder is still
  open, perhaps minimized or on another workspace, with LEVEL on. Close
  it or turn LEVEL off.
- **A source is missing from the list**: it appears when PipeWire offers
  it. Check with `falcorecorder --list` or `pw-cli ls Node`. Applications
  are listed only while they play.
- **No sound on playback**: playback uses the default output. Check it in
  GNOME Settings → Sound, or in FalcoMixer.
- **The dnf install asks for falcomixer**: install FalcoMixer first from its
  [releases](https://github.com/markhawks/FalcoMixer/releases).
