# Falco Recorder — Specifiche di sviluppo per Codex

## 1. Visione di Falco Studio
Falco Studio sarà una famiglia di applicazioni audio Linux: FalcoMixer, Falco Recorder, Falco Effect e Falco Tuner. Non creare Falco Core in questa fase: valutare l'estrazione del codice comune solo quando emergano esigenze concrete.

## 2. Architettura e dipendenze
- FalcoMixer è attualmente in beta e deve restare installabile e utilizzabile autonomamente.
- Falco Recorder avrà un repository, una directory di sviluppo e un RPM separati.
- Recorder richiede FalcoMixer, sia installato sia in esecuzione. Dichiarare la dipendenza RPM usando il nome effettivo del pacchetto Mixer.
- Se Mixer non è attivo, Recorder deve avviarlo o guidare l'utente nell'avvio. Impedire la normale chiusura di Mixer mentre Recorder è attivo, con un messaggio esplicativo. Gestire comunque crash e disconnessioni senza perdere registrazioni già acquisite.
- PipeWire rimane il motore audio di sistema. Non implementare un motore audio sostitutivo.
- Mixer è il componente responsabile della gestione dei canali, del routing e dello stato condiviso. Recorder si occupa di acquisizione, riproduzione ed editing essenziale.

## 3. Analisi obbligatoria prima dello sviluppo
Individuare il repository FalcoMixer (chiedere il percorso se non disponibile). La sessione Codex di Recorder deve poter leggere Mixer, ma lavorare nella directory separata di Recorder.

Analizzare stack, build, licenza, API PipeWire/WirePlumber, enumerazione dinamica dei canali, gestione eventi, controlli, configurazione, componenti grafici e packaging RPM. Individuare il codice riutilizzabile senza duplicare la gestione dei canali. Non modificare Mixer senza autorizzazione esplicita: proporre prima eventuali modifiche minime e compatibili con la beta.

## 4. Integrazione Mixer–Recorder
- Recorder ottiene da Mixer l'elenco dei canali registrabili, con identificatori stabili per quanto consentito dal backend, nomi, stato e capacità.
- Valutare un'interfaccia IPC locale versionata (ad esempio D-Bus su session bus); verificare prima se Mixer possiede già un meccanismo adatto. Non assumere che esista già un'API.
- Sincronizzare bidirezionalmente volume, mute e routing quando i controlli si riferiscono allo stesso oggetto audio. Usare notifiche di cambiamento e prevenire cicli di aggiornamento.
- Distinguere guadagno hardware, livello di registrazione e volume di monitoraggio: non collegare automaticamente controlli semanticamente diversi.
- Pubblicare flussi PipeWire riconoscibili come Falco Recorder, affinché Mixer rilevi dinamicamente acquisizione e riproduzione e mostri le piste corrispondenti. Valutare come rendere visibile Recorder anche da fermo, senza creare flussi inutili.
- Gestire comparsa/scomparsa dei dispositivi, cambio routing e riavvio di PipeWire/Mixer. Evitare feedback audio e registrazione accidentale del proprio playback.

## 5. MVP funzionale
Obiettivo: alternativa leggera ad Audacity per operazioni quotidiane, non una DAW completa.
- Selezione della sorgente da registrare fra i canali disponibili in Mixer (es. basso, microfono, browser).
- Registrazione con avvio, stop e indicazione di durata e livello; valutare pausa.
- Forma d'onda durante l'acquisizione e durante la riproduzione.
- Player integrato: apertura file, play, pausa, stop, navigazione cliccando sulla forma d'onda e zoom temporale.
- Selezione di un intervallo e taglio rapido, con possibilità di annullare prima del salvataggio.
- Salvataggio/esportazione WAV come proposta iniziale; valutare altri formati in seguito.
- Valutare registrazione simultanea di più sorgenti e scelta fra mix unico e tracce separate: presentare opzioni prima di implementare il multitraccia.
- Proteggere le registrazioni da sovrascritture accidentali; segnalare errori disco e disconnessioni.

Fuori perimetro iniziale: plugin effetti, DAW multitraccia complessa, automazioni, Falco Core, editor avanzato.

## 6. Interfaccia grafica
Riprendere la grafica reale di FalcoMixer: stessa tecnologia quando sensato, palette, font, pulsanti, spaziature, icone e convenzioni. Estetica apparecchiature audio fine anni Settanta e anni Ottanta: display a LED, meter leggibili, pannelli e controlli rétro coerenti con Mixer. Non inventare una nuova identità grafica.

Proposta di layout: selettore sorgente e meter, grande area centrale per forma d'onda e cursore temporale, comandi di trasporto, selezione/taglio e salvataggio. Sviluppare e confrontare la bozza con Mixer aperto sullo stesso desktop.

## 7. Collaudo su Fedora
- Mixer installato da solo: nessuna regressione e nessuna dipendenza da Recorder.
- Installazione RPM Recorder: risoluzione della dipendenza Mixer tramite DNF, se disponibile nel repository configurato.
- Entrambe le applicazioni attive: rilevamento dinamico dei flussi, aggiornamento bidirezionale dei controlli, selezione sorgenti, registrazione e playback.
- Verificare basso e audio browser; distinguere monitoraggio da registrazione.
- Verificare navigazione forma d'onda, taglio, annullamento, salvataggio e riapertura.
- Verificare tentativo di chiusura Mixer con Recorder attivo, crash, hotplug e recupero dei dati.
- Misurare latenza, CPU, memoria e stabilità; non alterare globalmente quantum o sample rate senza autorizzazione.

## 8. Prima consegna richiesta a Codex
1. Analisi del repository Mixer e inventario dei componenti riutilizzabili.
2. Proposta architetturale motivata, con contratto di comunicazione e dipendenze.
3. Elenco delle modifiche eventualmente necessarie a Mixer, da approvare prima di eseguirle.
4. Struttura del repository Recorder, milestone MVP e strategia RPM.
5. Bozza grafica funzionante o prototipo, coerente con Mixer, dopo l'analisi e senza modifiche non autorizzate al repository Mixer.

Non dare per verificati stack, API, percorsi o nomi dei pacchetti: ricavarli dal codice reale. Segnalare le decisioni ancora aperte e non introdurre astrazioni speculative.
