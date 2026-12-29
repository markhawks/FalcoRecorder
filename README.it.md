# <img src="packaging/io.github.markhawks.FalcoRecorder.svg" width="64" alt="" align="absmiddle"> FalcoRecorder

Registratore audio leggero per Linux, pensato per affiancare
[FalcoMixer](https://github.com/markhawks/FalcoMixer). Registra in WAV una
sorgente PipeWire alla volta: un ingresso di microfono o di scheda audio,
ciò che senti su un'uscita, oppure una singola applicazione. Ascolta e taglia
anche file audio e li salva in WAV o MP3.

**Fedora 45 · 0.2.0 Beta 3**
[Guida all'uso](HOWTO.it.md) · [English documentation](README.md) · [Note di sviluppo](docs/SVILUPPO.it.md)

![FalcoRecorder con un file aperto](docs/screenshot-it.png)

[Demo con audio simulato](docs/demo.png)

## Installazione

Scarica l'RPM dalla [pagina Releases](https://github.com/markhawks/FalcoRecorder/releases)
e installalo con dnf. Il pacchetto richiede `falcomixer`: installalo prima dalle
[release di FalcoMixer](https://github.com/markhawks/FalcoMixer/releases).

```bash
sudo dnf install ./falcorecorder-0.2.0-*.fc45.x86_64.rpm
```

Avvia **FalcoRecorder** dal menu delle applicazioni, oppure con `falcorecorder`.
Col tasto destro sull'icona trovi **Apri demo** (audio simulato, non registra
nulla). In File puoi usare **Apri con → FalcoRecorder** sui file audio.

## Cosa fa

- **Registra** da PipeWire. Scegli un ingresso, *Ciò che senti* (il monitor
  di un'uscita) o una singola applicazione. Puoi registrare tutti i canali
  della sorgente oppure un solo canale in mono. All'inizio è scelto l'ingresso
  predefinito del sistema, poi l'ultima sorgente usata.
- **File al sicuro.** Le registrazioni sono WAV a 24 bit, salvate
  automaticamente in `~/Musica/FalcoRecorder` e mai sovrascritte (la vecchia cartella `Falco Recorder` viene spostata lì
  al primo avvio). Durante la
  registrazione il file è un `.wav.part` con l'intestazione aggiornata ogni
  secondo. Se la sorgente sparisce, il disco non tiene il passo o il
  programma si chiude male, l'audio già acquisito resta e viene recuperato
  all'avvio successivo.
- **Livello prima di REC.** Il meter mostra la sorgente scelta prima di
  registrare. Si spegne con **LIVELLO**.
- **Livello di registrazione, volume di ascolto e bilanciamento.** **IN** regola il
  guadagno di ciò che registri, da −30 a +20 dB. **OUT** regola il volume di
  riproduzione del Recorder, con bilanciamento **BAL**, meter d'uscita
  stereo L/R e pulsanti mute per entrambi. Il mute di un ingresso è quello
  di sistema, allineato a GNOME. Il resto è del Recorder: il volume del
  dispositivo resta a GNOME o a FalcoMixer.
- **Controlli di tono.** Bassi, medi e alti (±12 dB) per la registrazione e
  per l'ascolto, in un pannello che si può nascondere. Il tono di
  registrazione entra nel file; quello di ascolto cambia solo ciò che senti.
- **Icona nella barra in alto**, come in FalcoMixer: un clic riporta la
  finestra in primo piano.
- **Comandi da piastra.** INIZIO, REW, REC, PLAY, PAUSA, STOP, FF. La cassetta gira
  in riproduzione e avvolgimento, REC lampeggia durante la registrazione.
- **Apre file audio.** WAV, MP3, FLAC, Ogg Vorbis, M4A/AAC, ALAC, AIFF e audio
  MKV/WebM. I file compressi vengono convertiti in un WAV temporaneo. Il file
  aperto non viene mai modificato.
- **Taglio e annulla** senza toccare il file registrato. Seleziona un tratto e
  premi Canc, oppure Ctrl+Z per annullare. *Salva con nome* scrive la
  versione tagliata.
- **Salva in WAV o MP3.** Con un nome che finisce in `.mp3` salva in MP3
  (bit rate variabile, circa 190 kbit/s).
- **Navigazione nella ripresa.** Zoom con la rotella del mouse, panoramica e
  barra di scorrimento per spostarsi. Il menu col tasto destro ha tutti i
  comandi.
- Interfaccia in inglese o italiano: per impostazione predefinita segue la
  lingua di FalcoMixer.

Registrazione e riproduzione reali passano solo da PipeWire. I file audio
vengono decodificati con [Symphonia](https://github.com/pdeljanov/Symphonia).
L'MP3 è codificato con [LAME](https://lame.sourceforge.io/), incluso nel
programma.

## Cosa manca ancora

- Scelta dell'uscita di riproduzione. Oggi si usa l'uscita predefinita del
  sistema.
- Ascolto in diretta della sorgente durante la registrazione.
- Integrazione con FalcoMixer: elenco canali e controlli condivisi. Oggi il
  Recorder parla solo con PipeWire. Il contratto D-Bus è
  [proposto](docs/SVILUPPO.it.md#contratto-proposto-da-approvare-prima-di-modificare-mixer)
  ma non realizzato.
- Registrazione con gli effetti di FalcoMixer. Il Recorder prende gli
  ingressi prima del Mixer; per registrare ciò che il Mixer suona scegli
  *Ciò che senti* sulla sua uscita.
- Registrazione di più sorgenti insieme e montaggio multitraccia.

È una versione beta: segnala i problemi in
[Issues](https://github.com/markhawks/FalcoRecorder/issues).

## Compilare dai sorgenti

```bash
sudo dnf install rust cargo gcc gtk4-devel pipewire-devel clang-libs pkgconf-pkg-config
cargo run --locked              # registrazione reale
cargo run --locked -- --demo    # audio simulato
cargo run --locked -- --list    # sorgenti offerte da PipeWire
```

Serve GTK 4.10 o successivo. Per costruire l'RPM:

```bash
sudo dnf install rpm-build desktop-file-utils
packaging/build-rpm.sh          # risultato in target/rpmbuild/RPMS
```

Test: `cargo test`. Con PipeWire attivo, `cargo test -- --ignored` registra e
riproduce anche audio reale. Questi test suonano un tono su un'uscita per
qualche secondo, quindi abbassa prima il volume.

## Licenza

AGPL-3.0-or-later, come FalcoMixer. Il foglio di stile e il falco in
`assets/falcomixer/` vengono da FalcoMixer (AGPL-3.0-or-later): vedi il
[README](assets/falcomixer/README.md). Le librerie incluse mantengono le loro
licenze: Symphonia (MPL-2.0), LAME tramite `mp3lame-sys` (LGPL) e i crate Rust
elencati in `Cargo.lock` (MIT, Apache-2.0 e simili). L'RPM installa i
sorgenti completi, con tutte le dipendenze, in `/usr/share/falcorecorder/source`.
