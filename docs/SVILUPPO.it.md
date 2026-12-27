# FalcoRecorder — note di sviluppo

Dettagli tecnici, analisi di FalcoMixer e contratto IPC proposto. Specifica del progetto: [FalcoRecorder_SPEC.md](FalcoRecorder_SPEC.md). Per l'uso vedere [README](../README.it.md) e [HOWTO](../HOWTO.it.md).

## Avvio
```bash
cargo run                 # registrazione reale da PipeWire
cargo run -- --demo       # demo con audio simulato, nulla viene registrato
cargo run -- --list       # elenco delle sorgenti registrabili
```
Compilazione: servono `gtk4-devel` e `pipewire-devel`.

## Cosa è reale (modalità predefinita)
- **Sorgenti** lette dal registry PipeWire e aggiornate quando si collegano o scollegano dispositivi: *Ingressi* (microfoni, schede audio), *Ciò che senti* (monitor di un'uscita), *App* (la riproduzione di una singola applicazione). Esclusi i flussi del Recorder stesso.
- **Una sorgente alla volta.** Predefinita: l'ingresso predefinito del sistema; poi viene ricordata l'ultima scelta per `node.name` in `~/.config/falcorecorder/source`. Se non è collegata si usa l'ingresso predefinito e lo si segnala.
- **Canali**: tutti i canali della sorgente (WAV multicanale) oppure un solo canale in mono (per esempio solo l'ingresso 1 di una scheda a due ingressi).
- **WAV PCM 24 bit** alla frequenza del grafo PipeWire, salvato automaticamente in `~/Music/FalcoRecorder` (o `--dir`) con nome `FalcoRecorder AAAA-MM-GG HH-MM-SS.wav`. Mai sovrascritto.
- **Sicurezza dei dati**: durante la registrazione il file è `NOME.wav.part`, bloccato e con intestazione aggiornata ogni secondo. Se la sorgente sparisce la registrazione si ferma e il parziale è salvato con il motivo. Dopo un crash, al riavvio i `.part` diventano `NOME (recovered).wav`. Coda limitata verso il disco: se il disco non tiene il passo la registrazione si ferma e il file è conservato. Limite di 4 GB del formato WAV (circa 4 ore in stereo a 48 kHz) con arresto e avviso.
- Chiudendo la finestra durante una registrazione il file viene completato prima dell'uscita.
- **Riproduzione** della registrazione appena fatta o di un file audio aperto (pulsante Apri: WAV PCM 16/24/32 bit o float; MP3, FLAC, Ogg Vorbis, M4A/AAC, ALAC, AIFF, MKV/WebM audio decodificati con Symphonia in un WAV temporaneo in `~/.cache/falcorecorder/decoded`, rimosso quando il file non è più mostrato; il file aperto non viene mai modificato; Salva con nome scrive sempre WAV), sull'uscita predefinita, con uno stream "FalcoRecorder" che legge dal disco. PLAY, PAUSA (Spazio), STOP; clic sulla forma d'onda, frecce e Inizio/Fine spostano anche la riproduzione. REC ferma prima la riproduzione, così "ciò che senti" non registra il Recorder stesso.
- **Taglio e annulla** (Canc, Ctrl+Z, menu col tasto destro): non distruttivi. Il file registrato non cambia; il taglio vale per schermo e riproduzione e Salva con nome scrive la versione tagliata nello stesso formato (byte audio copiati, non convertiti). Con tagli non salvati, Nuova traccia, Reset e chiusura chiedono conferma.
- **Nuova traccia** (Ctrl+N) svuota lo schermo lasciando il file nella sua cartella; **RESET** chiede se togliere solo dallo schermo o spostare il file nel Cestino (mai cancellazione definitiva).
- **Traccia**: rotella = zoom attorno al puntatore, Maiusc+rotella scorre, tasto destro = menu con trasporto, vista e modifica. Meter con salita immediata e discesa graduale, valore in dB aggiornato 4 volte al secondo.
- **Informazioni**: clic su logo e nome, come in FalcoMixer (versione, edizione, licenza).
- **Salva con nome**: copia completa del file corrente con nome e cartella scelti (`.wav` aggiunto se manca); l'originale con data e ora resta. La copia passa da un file temporaneo, quindi la destinazione è sempre il file vecchio o quello nuovo completo; la sovrascrittura è confermata dalla finestra di dialogo.
- **Salva con nome in MP3**: con un nome che finisce in `.mp3` la ripresa (con i tagli) viene codificata con LAME, incluso nel programma (`mp3lame-sys`, LGPL), VBR qualità V2 (circa 190 kbit/s) con intestazione LAME/Xing per durata e ricerca esatte. Oltre due canali: mix in stereo (canali dispari a sinistra, pari a destra). Dopo il salvataggio in MP3 ascolto e modifiche proseguono sul WAV originale; i tagli risultano salvati.
- **Display**: nome del file in ascolto o in registrazione sotto DURATA/ZOOM. **Barra di scorrimento** sotto la panoramica per percorrere tutta la ripresa a qualsiasi zoom.
- **Chiusura dal sistema** (SIGTERM, SIGINT, SIGHUP): chiude il file e la sorgente come il pulsante di chiusura, senza chiedere; i tagli non salvati vanno persi, il file registrato no.
- **Sorgente e canali** sono nel riquadro del meter: il menu mostra il nome intero del dispositivo anche alla larghezza minima della finestra (il tipo è nel colore della barretta, nell'elenco e nel tooltip).
- **Pacchetto RPM** (`packaging/`): `packaging/build-rpm.sh` crea in `target/rpmbuild` un archivio sorgente con le dipendenze incluse (build offline `--frozen`) e lancia `rpmbuild` (serve `rpm-build`). Il pacchetto `falcorecorder` installa programma, voce di menu `io.github.markhawks.FalcoRecorder.desktop` (con azione Demo), icona scalabile e archivio sorgente in `/usr/share/falcorecorder/source` (AGPL). Dipende da `falcomixer`. Lo stile e il falco di FalcoMixer sono copiati in `assets/falcomixer/` e incorporati nel binario; l'icona del Recorder è nuova: stesso stile grafite e falco, con cassetta e punto REC.
- Meter e forma d'onda mostrano i picchi reali durante la registrazione.
- **Livello prima di REC**: il meter mostra la sorgente scelta (e il singolo canale) già prima di registrare, con un flusso PipeWire di sola misura (`falcorecorder-meter`) che non scrive nulla. Si spegne con il pulsante LIVELLO accanto al nome della sorgente (scelta ricordata in `~/.config/falcorecorder/meter`); mentre è acceso la sorgente resta aperta e il sistema può mostrare il microfono in uso. Si ferma durante riproduzione, apertura e salvataggio; REC sostituisce il flusso di misura con quello di registrazione.
- **Trasporto da piastra**: tasti con icone (REW, REC, PLAY, PAUSA, STOP, FF), REC e lo stato nel contatore lampeggiano durante la registrazione. REW/FF avvolgono a 8× (Maiusc+←/→), fermano la riproduzione; di nuovo lo stesso tasto o STOP fermano il nastro dove si trova.
- **Cassetta** disegnata (originale, Cairo): le bobine girano in PLAY e REC, all'indietro o veloci con REW/FF; il nastro passa da sinistra a destra con la posizione e la bobina più piena gira più lenta. Finestrella rossa in registrazione. In `--demo` segue l'audio simulato.

## Cosa non c'è ancora
- Scelta dell'uscita di riproduzione e volume di ascolto (si usa l'uscita predefinita; il volume si regola dal sistema o da Mixer).
- Ascolto in diretta della sorgente durante la registrazione.
- Integrazione con FalcoMixer (elenco canali, controlli condivisi): Recorder oggi parla solo con PipeWire.
- Registrazione di più sorgenti insieme, altri formati.

## Demo
`--demo` mantiene il prototipo con livelli sintetici: REC, PLAY/PAUSA/STOP, selezione, taglio e annulla a più livelli, zoom e panoramica funzionano solo sul modello simulato.

Tastiera: R registra/ferma, Spazio play/pausa, Esc stop, Maiusc+←/→ riavvolgi/avanti veloce, Canc o Ctrl+X taglia (demo), Ctrl+Z annulla (demo), +/− zoom, ←/→ ±1 s, Inizio/Fine. I tasti premuti dentro un popover (sorgente, impostazioni) restano al popover.

Lingua: interfaccia in inglese per impostazione predefinita, italiano disponibile. L'ingranaggio nella barra superiore apre le impostazioni con tre scelte: "Auto · FalcoMixer" (predefinita), English, Italiano. La scelta è salvata in `~/.config/falcorecorder/language` (`mixer`, `en`, `it`). Con "Auto" Recorder legge, senza mai scriverlo, `~/.config/falcomixer/language` e lo sorveglia: un cambio di lingua in Mixer si applica subito. Senza quel file vale l'inglese, come in Mixer. Il file è una preferenza interna di Mixer, non un'interfaccia pubblicata: quando esisterà il contratto IPC la lingua dovrebbe arrivare da lì. `--lang en|it` forza la lingua per una sola sessione senza salvarla.

Opzioni di sviluppo: `--size 1366x768` imposta la dimensione iniziale; `--snapshot file.png` imposta uno stato d'esempio, salva la finestra in PNG ed esce (GNOME su Wayland non permette catture di schermo da altri programmi).

Sorgenti: `src/main.rs` (argomenti, `--list`), `src/ui.rs` (finestra, comandi, impostazioni), `src/live.rs` (registrazione reale lato GTK), `src/pw.rs` (thread PipeWire: registry, sorgente predefinita, stream di cattura), `src/wav.rs` (scrittura, pubblicazione e recupero WAV), `src/i18n.rs` (lingua), `src/draw.rs` (Cairo), `src/demo.rs` (modello della ripresa e demo).

Test: `cargo test --offline`. Con PipeWire attivo anche `cargo test --offline -- --ignored`: controlla il livello prima di REC sul singolo canale senza file scritti, riproduce un tono con `pw-play` sull'uscita HDMI 3 e lo registra come applicazione e come uscita (anche un solo canale), simula una disconnessione e un crash con recupero, riproduce il file sull'uscita HDMI 3 mentre un secondo Recorder la registra (controllo dell'audio, pausa e ripresa), prova Salva con nome, e apre l'ingresso predefinito per mezzo secondo cancellando il file.

## Inventario del Mixer

Analisi del checkout e5c89e6. Cargo, Rust 2024, GTK4 0.11.5 (GTK ≥ 4.10), TOML, feature pipewire (pipewire 0.10.1 e glib-unix). AGPL-3.0-or-later per codice e risorse originali. Pacchetto binario senza libreria pubblica. Prima della distribuzione propongo la stessa licenza per Recorder, con attribuzioni, sorgenti e verifica delle licenze delle dipendenze.

- src/registry.rs segue nodi, porte e link tramite registry PipeWire, inclusi seriali e metadati dei playback. src/routing.rs costruisce il piano, verifica gli endpoint e gestisce i link con pw-link. src/audio.rs implementa il filtro e gli slot applicativi. Nessuna API diretta WirePlumber individuata. Verificare l'interazione con le sue politiche di connessione su Fedora.
- src/model.rs tratta livelli in decimi di dB, mute indipendenti, pan, solo e LINK. Il modello a indici fissi e i picchi di backend.rs non descrivono da soli tutte le applicazioni dinamiche. live.rs gestisce notifiche tramite mpsc e timer GLib, arresto e chiusura. names.rs e profiles.rs gestiscono preferenze locali nella configurazione utente, con profili TOML. Restano proprietà di Mixer.
- main.rs espone --list testuale, --preview, --inspect, --demo e --live. tray.rs usa GIO D-Bus per l'indicatore e il menu. Manca un contratto di controllo. Evitare parsing della CLI e lettura dei profili.
- ui.rs, draw.rs e led.rs dipendono da componenti interni e preferenze del Mixer. La demo carica direttamente style.css e falcon.svg da themes/studio-dark, conserva font GTK, classi top, brand e key e colori della palette. Per l'RPM proporrei di includere in fase di preparazione dei sorgenti solo le risorse grafiche da una revisione identificata, con licenza, senza dipendere dalla directory di sviluppo.

## Contratto proposto, da approvare prima di modificare Mixer

1. Nel solo Live registrare con GIO sul bus di sessione io.github.markhawks.FalcoMixer.Live, percorso /io/github/markhawks/FalcoMixer/Recorder, interfaccia io.github.markhawks.FalcoMixer.Recorder1. Se assente, offrire avvio con falcomixer --live e attendere il servizio. Non avviare automaticamente il routing. Se manca l'interfaccia, indicare versione incompatibile.
2. Attach() → sessione, revisione uint64, elenco aa{sv}. Ogni canale espone id logico, nome, tipo, disponibilità, capacità, formato, endpoint corrente, controlli con identificatore dell'oggetto, volume in decimi di dB, mute e destinazioni consentite quando applicabili. Identità persistente solo se non ambigua. Seriali PipeWire validi nella generazione corrente, mai ripristinare per solo nome. Snapshot() per riallinearsi. Sottoscrivere Changed(revisione, modificati, rimossi, origine) prima di Attach, scartare eventi già inclusi, rileggere se manca una revisione.
3. SetControl(id, proprietà, valore, revisione) sul modello esistente. Mixer valida, rifiuta conflitti e pubblica il risultato effettivo anche per modifiche locali. Aggiornare GTK senza reinviare comandi. Separare gain hardware, trim di registrazione e ascolto. PrepareCapture(id, revisione) verifica la sorgente, BindStream collega tramite Mixer lo stream creato da Recorder senza autoconnect. Iniziare da una sorgente pre-fader disponibile, senza dirottare link esistenti. I punti post-fader richiedono verifica e potenziali uscite aggiuntive del filtro.
4. Associare Attach al mittente D-Bus. Detach o perdita del proprietario liberano la sessione. Mostrare presenza a riposo senza stream. Intercettare uscita da finestra e menu prima dello stop, con messaggio esplicativo. Nessuna dipendenza inversa. Riconoscere application.id io.github.markhawks.FalcoRecorder, media.name distinti, Stream/Input/Audio e Stream/Output/Audio. Aggiungere gestione esplicita per la cattura. Escludere playback proprio e percorsi di ritorno, monitor spento di default.
5. Se sorgente, percorso o servizio spariscono, interrompere la presa, svuotare la coda e conservare il parziale. Ripetere Attach e chiedere conferma prima di riprendere. Nessuna modifica globale a quantum o frequenza.

## Tappe e struttura

- Ora src/main.rs per GTK, src/demo.rs per interazioni simulate, senza Falco Core.
- Poi src/mixer.rs client GIO e prove con servizio di test, quindi integrazione con le sole modifiche sopra autorizzate. src/audio.rs per stream PipeWire e coda limitata verso un thread disco. File temporanei esclusivi, PCM e metadati recuperabili, avviso e stop su overflow o errore disco. Durata dai frame. Valutare pausa di registrazione dopo i test di continuità.
- src/document.rs per WAV, picchi, playback, zoom, taglio non distruttivo e annulla. Esportazione tramite temporaneo con pubblicazione senza sovrascrittura. In seguito scegliere fra mix unico (semplice, irreversibile) e tracce separate (editing indipendente, più disco e sincronizzazione).
- packaging/falcorecorder.spec separato con Requires: falcomixer e gtk4 >= 4.10, vincolo minimo alla prima release IPC quando nota. La beta installata (verificato il 2026-12-27: falcomixer-0.1.0-0.4.beta4.fc44) non offre il contratto. Seguire packaging/build-rpm.sh e falcomixer.spec per sorgenti vendorizzati, build e test Cargo --frozen --release. Verificare DNF con repository configurato e Mixer da solo.
- Collaudo Fedora a 1366×768 e 1920×1080 con entrambe le finestre, tastiera, basso e browser, controlli nei due sensi, feedback, uscita e crash, hotplug e riavvio PipeWire, disco pieno, recupero, riapertura WAV, CPU, RAM e latenza.
