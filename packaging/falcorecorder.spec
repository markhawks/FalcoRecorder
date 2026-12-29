%global debug_package %{nil}
%global appid io.github.markhawks.FalcoRecorder
Name: falcorecorder
Version: 0.2.0
Release: 0.7.beta3%{?dist}
Summary: Light PipeWire recorder, companion to FalcoMixer
License: AGPL-3.0-or-later AND MPL-2.0 AND LGPL-2.0-or-later AND LGPL-3.0-only AND MIT AND Apache-2.0 AND (Apache-2.0 WITH LLVM-exception) AND BSD-3-Clause AND ISC AND Unicode-3.0
Source0: %{name}-%{version}.tar.gz
BuildRequires: rust cargo gcc clang-libs gtk4-devel pipewire-devel pkgconf-pkg-config desktop-file-utils
Requires: falcomixer
Requires: gtk4 >= 4.10
Requires: pipewire
# wpctl: the source mute button switches the system mute of an input.
Requires: wireplumber

%description
FalcoRecorder records one PipeWire source at a time (an input, what an
output plays, or a single application) into 24-bit WAV files that survive
crashes and disconnections. It shows the level before recording, plays the
take back, opens audio files (WAV, MP3, FLAC, Ogg, M4A, AIFF), cuts and
undoes without touching the recorded file, and saves under a new name as WAV or MP3, with
the look of FalcoMixer.

%prep
%autosetup -n %{name}-%{version}

%build
# Shown in About, next to the version.
export FALCORECORDER_RPM=%{version}-%{release}
cargo build --frozen --release

%install
install -Dm755 target/release/falcorecorder %{buildroot}%{_bindir}/falcorecorder
install -Dm644 packaging/%{appid}.desktop %{buildroot}%{_datadir}/applications/%{appid}.desktop
install -Dm644 packaging/%{appid}.svg %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/%{appid}.svg
# Corresponding source, as the AGPL asks.
install -Dm644 %{SOURCE0} %{buildroot}%{_datadir}/%{name}/source/%{name}-%{version}.tar.gz

%check
desktop-file-validate packaging/%{appid}.desktop
cargo test --frozen --release

%files
%license LICENSE assets/falcomixer/README.md
%doc README.md README.it.md HOWTO.md HOWTO.it.md
%{_bindir}/falcorecorder
%{_datadir}/applications/%{appid}.desktop
%{_datadir}/icons/hicolor/scalable/apps/%{appid}.svg
%{_datadir}/%{name}/

%changelog
* Tue Dec 29 2026 FalcoRecorder developers - 0.2.0-0.7.beta3
- New icon: a cassette recorder seen from above, in the style of
  FalcoTuner and FalcoDistortion.

* Tue Dec 29 2026 FalcoRecorder developers - 0.2.0-0.6.beta2
- Tone panel redrawn: larger knobs in two framed groups, EQ REC and
  EQ PLAY, each filling half the panel, with frequency labels.
- FLAT button puts the three bands of a group back to 0 dB.

* Mon Dec 28 2026 FalcoRecorder developers - 0.2.0-0.5.beta1
- START key: back to the beginning while playback goes on.
- Mute buttons for source and playback; the mute of an input is the system
  mute, in step with GNOME (requires wireplumber for wpctl).
- Stereo L/R output meter and playback balance; mono files play on both
  sides.
- Tone controls (bass, middle, treble) for recording and playback, in a
  panel that can be hidden.
- Top bar icon with Show and Quit.

* Sun Dec 27 2026 FalcoRecorder developers - 0.1.0-0.4.alpha2
- Recording level (IN) and playback volume (OUT) of the Recorder.
- Larger cassette filling its face.
- Name shown as FalcoRecorder; recordings in Music/FalcoRecorder, the old
  "Falco Recorder" folder moved there on the first start.
- About shows the package version-release.

* Sun Dec 27 2026 FalcoRecorder developers - 0.1.0-0.3.alpha1
- Open a file from the command line and with "Open with" in Files.
- English and Italian README and HOWTO.

* Sun Dec 27 2026 FalcoRecorder developers - 0.1.0-0.2.alpha1
- Open MP3, FLAC, Ogg, M4A/AAC, ALAC, AIFF (Symphonia decoder).
- Save as MP3 (LAME, built in); cut, undo, new track, reset.
- Source list in the meter face with whole device names.
- File name on the display, scroll bar under the waveform, zoom wheel,
  right-click menu, About with version.
- Clean shutdown on SIGTERM, SIGINT and SIGHUP.
* Sun Dec 27 2026 FalcoRecorder developers - 0.1.0-0.1.alpha1
- First package: PipeWire recording, level before REC, playback, Save As.
