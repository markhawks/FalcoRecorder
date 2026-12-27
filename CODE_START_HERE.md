# Falco Recorder — consegna per il prossimo assistente

Apri questo progetto e continua da qui. Per Codex in VS Code, apri la cartella FalcoRecorder. Per Claude Code, esegui `claude` dalla cartella del repository. Leggi `CLAUDE.md`, poi `FalcoRecorder_SPEC.md` e `docs/SVILUPPO.it.md`.

## Richiesta iniziale
Completa una bozza funzionante e coerente dell'interfaccia Falco Recorder e prepara il progetto per lo sviluppo incrementale. FalcoMixer è analizzato in `docs/SVILUPPO.it.md`. Il suo repository è in `../FalcoMixer` per questo ambiente, ma non modificarlo senza autorizzazione esplicita dell'utente.

## Stato del prototipo
- UI GTK4 in `src/main.rs`.
- Stato e trasporto simulati in `src/demo.rs`.
- Per avviare: `cargo run -- --demo`.
- REC/PLAY e livelli sono simulati. Non esiste ancora acquisizione o riproduzione audio reale.
- Il tema e il logo arrivano dal percorso di sviluppo `../FalcoMixer/themes/studio-dark/`. Serve una soluzione autonoma per il futuro RPM.
- Non c'è ancora API Mixer per Recorder. Il contratto ipotizzato in `docs/SVILUPPO.it.md` è soltanto una proposta.

## Comportamento richiesto
Prima ispeziona il codice e lo stato Git. Non duplicare codice Mixer, non alterare il suo repository e non dare per esistenti API non verificate. Se la sessione desktop è accessibile, avvia Recorder e Mixer in modalità demo e confronta la UI alle dimensioni previste dalla specifica. In ambienti senza accesso al display, segnala il limite.

Mantieni una separazione chiara fra simulazione e funzioni reali. Per ora concentrati su qualità e usabilità dell'interfaccia. Poi proponi un contratto D-Bus versionato da sottoporre all'utente prima di qualsiasi modifica al Mixer. Audio tramite PipeWire, file WAV, recupero delle registrazioni parziali e RPM separato sono passi successivi.

Non chiedere all'utente di eseguire verifiche che puoi eseguire nel workspace. Prima di concludere, riporta modifiche, verifiche svolte e limitazioni residue.
