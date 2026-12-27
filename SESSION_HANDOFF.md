# Chiusura sessione — Falco Recorder (2026-12-27)

## Ripartenza
Repository Git pubblico: https://github.com/markhawks/FalcoRecorder (ramo `main`).
Prima pre-release: `v0.1.0-alpha.1`, con RPM e SRPM `0.1.0-0.3.alpha1.fc44`.
Leggere `CLAUDE.md`, poi `docs/SVILUPPO.it.md` per lo stato tecnico, l'analisi di FalcoMixer e il contratto D-Bus proposto.
Documentazione pubblica da tenere allineata, in inglese e italiano: `README.md`, `README.it.md`, `HOWTO.md`, `HOWTO.it.md`.

Compilazione: `gtk4-devel`, `pipewire-devel`, `gcc`, `clang-libs`; `rpm-build` per l'RPM. Sono tutti installati.
Avvio: `cargo run`, `cargo run -- --demo`, `cargo run -- FILE`.

## Regole dell'utente
- FalcoMixer va trattato in sola lettura: modificarlo solo con autorizzazione esplicita.
- Non presentare l'audio simulato come reale.
- Costruire l'RPM solo su richiesta, aumentando `Release` nello spec.
- Push e release su GitHub solo su richiesta. Convenzione: tag `v0.1.0-alpha.N`, pre-release, RPM e SRPM allegati.

## Stato: cosa è reale
- **Registrazione PipeWire** di una sorgente alla volta: ingressi, "ciò che senti" (monitor delle uscite) o una singola applicazione.
  - Tutti i canali, oppure un solo canale in mono.
  - WAV a 24 bit in `Musica/Falco Recorder`, mai sovrascritto.
  - File `.part` con intestazione aggiornata ogni secondo e recupero dopo un crash.
  - Arresto con file salvato se la sorgente sparisce, se il disco non tiene il passo o al limite di 4 GB.
- **Livello prima di REC**, con un flusso PipeWire di sola misura e il pulsante LIVELLO.
- **Riproduzione** sull'uscita predefinita: PLAY, PAUSA, STOP, REW/FF a 8×. Cassetta animata.
- **Apertura file**:
  - formati: WAV, MP3, FLAC, Ogg Vorbis, M4A/AAC, ALAC, AIFF, audio MKV/WebM;
  - da pulsante, da riga di comando e da "Apri con";
  - decodifica con Symphonia (`src/decode.rs`) in un WAV temporaneo in `~/.cache/falcorecorder/decoded`, rimosso quando il file non è più mostrato;
  - il file originale non viene mai toccato.
- **Taglio e annulla non distruttivi**: `wav::Segments`, `wav::Edited`, `wav::export`.
- **Salva con nome**:
  - in WAV, per copia o esportazione della versione tagliata;
  - in MP3 se il nome finisce in `.mp3` (`src/mp3.rs`): LAME incorporato tramite `mp3lame-sys`, VBR V2, tag Xing, mix in stereo oltre i 2 canali;
  - dopo l'MP3 la ripresa resta il WAV e i tagli risultano salvati (`Take.saved`).
- **Interfaccia**:
  - menu sorgente e canali nel riquadro del meter, con il nome intero del dispositivo a 983 px di larghezza;
  - nome del file sul display;
  - barra di scorrimento sotto la panoramica, zoom con la rotella;
  - menu col tasto destro, Nuova traccia, Reset (anche verso il Cestino), Informazioni con versione;
  - inglese e italiano, che seguono FalcoMixer.
- **Chiusura pulita** con SIGTERM, SIGINT e SIGHUP (`glib-unix`).
- **RPM**: richiede `falcomixer`, `gtk4 >= 4.10` e `pipewire`. Voce di menu con azione Demo e tipi MIME audio. Sorgenti AGPL in `/usr/share/falcorecorder/source`. Licenze nello spec: AGPL, MPL-2.0, LGPL e i crate Rust.
- **Simulato**: solo con `--demo`.

## Verifiche dell'ultima sessione
- `cargo fmt --check` ok. `cargo clippy --all-targets` senza avvisi.
- `cargo test`: 46 test passati.
- `cargo test -- --ignored`: 3 test reali su PipeWire, fra cui l'apertura di un MP3 e il salvataggio in MP3 di una ripresa tagliata.
- Decodifica verificata con file FLAC, Ogg, MP3, M4A e AIFF generati da ffmpeg.
- Codifica MP3 verificata a 44,1, 48, 96 e 1 kHz, in mono, stereo e a 4 canali, ridecodificando i file: durata esatta.
- Schermate a dimensione normale e minima.
- RPM costruito con i test in `%check`. Integrità del pacchetto verificata.
- **Non verificato a mano**:
  - finestra Apri con file compressi;
  - Salva con nome in MP3 dall'interfaccia;
  - "Apri con" da File;
  - menu col tasto destro, finestre di conferma, popover Informazioni;
  - rotella reale e barra di scorrimento col mouse;
  - SIGTERM durante una registrazione;
  - registrazioni lunghe e disco pieno reale.

## Situazione locale a fine sessione
- Installato `falcorecorder-0.1.0-0.2.alpha1`. Quella pubblicata è la 0.3: aggiornare con `sudo dnf upgrade ./falcorecorder-0.1.0-0.3.alpha1.fc44.x86_64.rpm`, scaricato dalla release o preso da `target/rpmbuild/RPMS/x86_64/`.
- Le registrazioni fatte dall'utente sono in `~/Musica/Falco Recorder`: non toccarle.
- FalcoMixer non è stato modificato.

## Prossimi passi proposti
1. Prova manuale delle parti non verificate, poi le segnalazioni dell'utente.
2. Scelta dell'uscita di riproduzione e volume di ascolto, tenuti separati dal livello di registrazione come chiede la specifica.
3. Ascolto in diretta durante REC, con protezione dalla registrazione del proprio playback.
4. Contratto D-Bus con FalcoMixer: da definire con l'utente; il lato Mixer richiede autorizzazione.
5. Revisione indipendente del codice nuovo: `decode.rs`, `mp3.rs`, barra di scorrimento, segnali.

## Revisione bug e sicurezza (2026-12-27)
Corretti:
- lettura di WAV ostili: formati assurdi, NaN/inf, FIFO e dispositivi;
- recupero dei `.part`: link simbolici, frequenze e canali assurdi, overflow;
- Salva con nome: file temporaneo esclusivo, mai sovrascrittura silenziosa quando si aggiunge `.wav`;
- pubblicazione su FAT/exFAT: rename se mancano i link fisici;
- pubblicazione del file prima di rilasciare il lock;
- campioni inviati al writer a blocchi di 50 ms, niente "Overflow" con buffer piccoli;
- mezzo frame non più scambiato per il limite di 4 GiB;
- cambio di formato a metà registrazione;
- ripresa vecchia azzerata a ogni REC;
- caricamento bloccato che si può abbandonare;
- errori di recupero mostrati, messaggi d'errore distinti.

Test: fuzz su 20.000 file WAV danneggiati. Decoder: file non audio, vuoti o di rumore rifiutati senza lasciare file parziali.
