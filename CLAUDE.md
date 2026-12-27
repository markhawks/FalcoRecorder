# Istruzioni per lavorare su Falco Recorder

## Obiettivo
Sviluppare Falco Recorder come applicazione audio Linux leggera, integrata con FalcoMixer, seguendo `FalcoRecorder_SPEC.md`. Leggere prima anche `docs/SVILUPPO.it.md` per l'analisi già svolta e lo stato tecnico; `README.md`/`README.it.md` e `HOWTO.md`/`HOWTO.it.md` sono la documentazione pubblica (inglese e italiano) da tenere allineata.

## Vincoli sul repository
- Lavorare solo nel repository FalcoRecorder.
- FalcoMixer è un repository separato e deve restare intatto senza autorizzazione esplicita dell'utente.
- Non copiare sorgenti interni di FalcoMixer. Riutilizzare soltanto le risorse grafiche già referenziate dalla demo e rispettare le relative attribuzioni/licenze.
- Prima di ogni modifica controllare lo stato Git e conservare eventuali cambiamenti locali.
- Non inventare API che FalcoMixer non espone. Il contratto D-Bus in `docs/SVILUPPO.it.md` è una proposta, non un'interfaccia già esistente. Chiedere autorizzazione prima di implementare la parte corrispondente in Mixer.
- Non introdurre motore audio alternativo a PipeWire, Falco Core, plugin effetti o DAW multitraccia complessa.

## Stato attuale
Rust 2024, GTK4 0.11.5, `pipewire` 0.10.1. Senza argomenti il programma registra davvero da PipeWire (`src/pw.rs`, `src/live.rs`, `src/wav.rs`): una sorgente alla volta fra ingressi, monitor delle uscite e applicazioni, tutti i canali o uno solo in mono, WAV 24 bit con file `.part` recuperabile. Livello della sorgente prima di REC (disattivabile), riproduzione della registrazione o di un WAV aperto sull'uscita predefinita con REW/FF, Salva con nome come copia, cassetta animata. `--demo` mantiene l'audio simulato. Taglio (Canc) e annulla sui file reali, non distruttivi: il file registrato resta intero, Salva con nome scrive la versione tagliata. Nuova traccia, Reset (anche nel Cestino), menu col tasto destro sulla traccia, rotella = zoom, Informazioni con versione sul logo. Apertura di MP3/FLAC/Ogg/M4A/AIFF tramite decodifica Symphonia (solo decoder: la riproduzione resta PipeWire) in un WAV temporaneo. Salva con nome in MP3 (nome .mp3) tramite LAME incorporato (`mp3lame-sys`, LGPL). Livello di registrazione IN (−30…+20 dB, software) e volume di riproduzione OUT del solo Recorder, salvati in `~/.config/falcorecorder/levels`; la cassetta occupa il suo riquadro. Apertura di un file da riga di comando e "Apri con". Pacchetto RPM in `packaging/` (`packaging/build-rpm.sh`, richiede `rpm-build`). Nessuna integrazione con Mixer.

Decisione dell'utente (2026-12-27): registrare direttamente da PipeWire prima del contratto IPC con Mixer, che resta da definire e non è un prerequisito della registrazione.

## Avvio
```bash
cargo run              # registrazione reale
cargo run -- --demo    # audio simulato
```
Servono `gtk4-devel` e `pipewire-devel` (installati).
Per confronto visivo, in un altro terminale:
```bash
falcomixer --demo
```
La build richiede GTK 4.10 o successivo. Lo stylesheet e il falco originali di FalcoMixer sono copiati senza modifiche in `assets/falcomixer/` (provenienza e licenza AGPL-3.0-or-later nel README lì) e incorporati nel binario: non si legge più `../FalcoMixer`. Se cambiano in Mixer, ricopiarli. Licenza del Recorder: AGPL-3.0-or-later come Mixer, richiesta dalle risorse incorporate.

## Architettura prevista
- Mixer mantiene enumerazione dispositivi/canali, routing e modello dei controlli condivisi.
- Recorder gestisce acquisizione, playback, forma d'onda, editing essenziale e file.
- Proporre IPC D-Bus locale, versionato, solo dopo aver verificato il codice reale e ottenere approvazione per le necessarie modifiche a Mixer.
- Audio attraverso PipeWire. Evitare loop e auto-registrazione del playback Recorder.
- Separare gain hardware, livello di registrazione e volume di monitoraggio.
- Salvare registrazioni parziali recuperabili in caso di disconnessione o errore.
- Il pacchetto futuro è separato e dipende dal nome RPM reale `falcomixer`.

## Sequenza di lavoro
1. Rendere robusta e rifinire la bozza UI, mantenendo stile e convenzioni di FalcoMixer.
2. Definire e revisionare insieme il contratto IPC con l'utente.
3. Implementare client Recorder e test con servizio D-Bus fittizio.
4. Solo con autorizzazione, introdurre in Mixer le modifiche IPC minime compatibili con la beta.
5. Aggiungere acquisizione PipeWire, salvataggio WAV, playback e taglio/annulla.
6. Preparare packaging RPM e prove Fedora.

Non dichiarare completate funzioni simulate. Riportare con chiarezza cosa è reale e cosa è ancora prototipo.
