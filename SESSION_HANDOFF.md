# Chiusura sessione — Falco Recorder (2026-12-27)

## Ripartenza
Repository Git pubblicato su GitHub: https://github.com/markhawks/FalcoRecorder (documentazione in `README.md`, `README.it.md`, `HOWTO.md`, `HOWTO.it.md`; note tecniche in `docs/SVILUPPO.it.md`).

Compilazione: `pipewire-devel` è installato nel sistema (la soluzione provvisoria con `scripts/pw-sdk.sh` è stata rimossa).

## Stato
- **Reale** (avvio senza argomenti): registrazione PipeWire di una sorgente alla volta — ingressi, "ciò che senti" (monitor delle uscite), singole applicazioni; tutti i canali o uno solo in mono; WAV PCM 24 bit in `~/Music/Falco Recorder`, mai sovrascritto; `.part` con intestazione aggiornata ogni secondo, recupero automatico dopo crash; arresto con file salvato se la sorgente sparisce, se il disco non tiene il passo o al limite di 4 GB; chiusura finestra attende il completamento del file. Sorgente predefinita = ingresso predefinito del sistema, poi l'ultima scelta (`~/.config/falcorecorder/source`). `--list` elenca le sorgenti.
- **Simulato**: solo con `--demo`.
- **Riproduzione**: registrazione corrente o WAV aperto, uscita predefinita, PLAY/PAUSA/STOP, posizione dal flusso PipeWire, spostamento durante la riproduzione. **Salva con nome**: copia tramite file temporaneo, l'originale resta.
- **Livello prima di REC**: flusso di sola misura (`sink: None` in `pw::Start`), pulsante LIVELLO, scelta in `~/.config/falcorecorder/meter`. Mai attivo con registrazione o riproduzione in corso.
- **Trasporto**: icone simboliche Adwaita nei tasti, REW/FF a 8× (`Tape::wind`), REC lampeggiante, cassetta disegnata in `draw::cassette` con `draw::Reels`.
- **Taglio/annulla reali**: `wav::Segments`/`wav::cut`/`wav::Edited`/`wav::export`; `Take.segments`/`Take.undo` allineati a `Tape.undo`.
- **Mancante**: scelta uscita, ascolto in diretta, integrazione Mixer, multitraccia. RPM: preparato, da costruire con `rpm-build` installato e provare con `dnf install`.
- Lingua: inglese predefinito, italiano; "Auto" segue `~/.config/falcomixer/language` in sola lettura.
- FalcoMixer non modificato. Vi sono comparsi, creati da altri processi, `CLAUDE_HANDOFF.md`, `CODEX_RESUME_TEMPLATE.md` (13:37) e `CODEX_RESUME.md` (13:51).

## Verifiche
- `cargo test --offline`: 29 test (uno salva `target/draw-test/cassette.png`). `cargo test --offline -- --ignored`: 3 test reali su PipeWire (livello prima di REC per canale, app, monitor con singolo canale, disconnessione, crash con `abort()` e recupero, riproduzione verificata registrandola da un secondo Recorder, pausa/ripresa, Salva con nome, ingresso predefinito con file cancellato).
- `cargo clippy --all-targets` pulito, `cargo fmt --check` ok.
- Snapshot della finestra in modalità reale e demo, inglese e italiano.
- Non verificato: clic reali sull'interfaccia durante una registrazione, Sound Blaster/M-Track (scollegate durante la sessione), registrazioni lunghe, disco pieno reale.

## Prossimi passi
1. Prova manuale: registrare basso/microfono/browser, singolo ingresso su M-Track, scollegare durante la registrazione.
2. Prova manuale di riproduzione, REW/FF, livello prima di REC, Apri e Salva con nome dall'interfaccia.
3. Taglio non distruttivo e salvataggio.
4. Contratto IPC con Mixer; poi vincolo di versione minima di `falcomixer` nello spec.

## Revisione bug e sicurezza (2026-12-27)
Corretti: lettura WAV ostili (formati assurdi, NaN/inf, FIFO/dispositivi), recupero `.part` (link simbolici, rate/canali assurdi, overflow), Salva con nome (file temporaneo esclusivo, mai sovrascrittura silenziosa con `.wav` aggiunto), pubblicazione su FAT/exFAT (rename se mancano i link fisici), pubblicazione prima di rilasciare il lock, campioni inviati al writer a blocchi di 50 ms (niente "Overflow" con buffer piccoli), mezzo frame non scambiato per limite 4 GiB, cambio formato a metà, ripresa vecchia azzerata a ogni REC, caricamento bloccato abbandonabile, errori di recupero mostrati, messaggi d'errore distinti. Test: fuzz di 20.000 file WAV danneggiati.
