# Guida all'uso di FalcoRecorder

[Panoramica e installazione](README.it.md) · [English guide](HOWTO.md)

![FalcoRecorder](docs/screenshot-it.png)

In alto ci sono tre riquadri: il **contatore** (stato, posizione, durata,
zoom e nome del file), la **cassetta** e il **riquadro sorgente** (sorgente,
canali, meter, cursori IN e OUT). Sotto c'è la forma d'onda, poi i tasti di trasporto, vista
e modifica.

## Registrare

1. Scegli la sorgente nel riquadro sorgente. L'elenco ha tre gruppi:
   - **Ingresso**: microfoni e ingressi delle schede audio;
   - **Ciò che senti**: tutto ciò che suona su un'uscita (il suo monitor);
   - **App**: ciò che suona una sola applicazione, per esempio una scheda
     del browser o un lettore musicale.

   Fermandoti col mouse su una voce ne vedi il nome intero. La prima volta è
   scelto l'ingresso predefinito del sistema, poi viene ricordata l'ultima
   scelta. Se quella sorgente non è collegata si usa l'ingresso predefinito
   e la barra di stato lo segnala.
2. Scegli i canali: **Tutti** registra tutti i canali della sorgente in un
   solo WAV. **Canale N** registra solo quell'ingresso in mono, per esempio
   l'ingresso 1 di una scheda a due ingressi.
3. Controlla il livello sul meter: mostra la sorgente prima di registrare.
   I picchi devono restare sotto la zona rossa. Il numero è il picco in dBFS.
   Spegni **LIVELLO** se non vuoi che la sorgente resti aperta quando non
   registri. Finché è acceso, GNOME mostra il microfono in uso.
   Regola **IN**, il livello di registrazione, se la sorgente è troppo
   bassa o troppo forte. Va da −30 a +20 dB, e un doppio clic lo riporta a
   0 dB. Meter e file lo seguono, anche durante la registrazione. Un
   guadagno eccessivo satura al fondo scala. Per il volume del dispositivo
   usa le impostazioni audio di GNOME o FalcoMixer.
4. Premi **REC** (o **R**). REC lampeggia e la forma d'onda cresce.
5. Premi **STOP** (o **R** o **Esc**). Il file è completo e si chiama
   `FalcoRecorder AAAA-MM-GG HH-MM-SS.wav`, in `Musica/FalcoRecorder`.
   Il pulsante ♫ nella barra in alto apre quella cartella.

Con `falcorecorder --dir CARTELLA` registri in un'altra cartella.
`falcorecorder --list` elenca tutte le sorgenti offerte da PipeWire.

### Se qualcosa va storto

- **La sorgente viene scollegata durante la registrazione**: la registrazione
  si ferma e quanto acquisito viene salvato, col motivo nella barra di stato.
- **Il disco è pieno o lento, oppure il file arriva a 4 GB** (limite del
  WAV, circa 4 ore in stereo a 48 kHz): la registrazione si ferma e il file
  resta.
- **Il programma o il computer si bloccano**: al prossimo avvio il file
  parziale `….wav.part` diventa `… (recovered).wav`.
- **Chiudi la finestra mentre registri**: prima viene completato il file.
- **Uscita dalla sessione o `kill`**: il file viene chiuso come quando chiudi
  la finestra.

## Ascoltare

- **PLAY** / **PAUSA** (Spazio) e **STOP** (Esc) riproducono la ripresa
  sull'uscita predefinita del sistema.
- **OUT** regola il volume di riproduzione del solo Recorder. Un doppio
  clic lo riporta a 100%. Non cambia né la registrazione né i file salvati.
- **BAL** bilancia la riproduzione fra sinistra e destra (doppio clic:
  centro). Un file mono suona su entrambi i lati.
- Il **meter L/R** sotto OUT mostra ciò che senti, dopo volume,
  bilanciamento e mute.
- I **pulsanti mute** accanto a IN e OUT agiscono subito. Con la sorgente
  mutata si registra silenzio e la registrazione continua. Con la
  riproduzione mutata il brano va avanti senza sentirsi.
- Quando la sorgente è un **ingresso** (un microfono o una scheda audio), il
  suo pulsante mute è il mute di sistema, lo stesso di GNOME e del tasto
  della tastiera. Funziona nei due sensi: mutato nel Recorder, l'ingresso
  tace per tutte le applicazioni, chiamate comprese; mutato da GNOME, il
  pulsante diventa rosso. Questo mute lo conserva il sistema. Per *Ciò che
  senti* e per le applicazioni il mute è solo del Recorder e non viene
  ricordato alla chiusura del programma. Il mute di OUT è sempre solo del
  Recorder.
- **INIZIO** (tasto Inizio) torna al principio. Se il brano sta suonando,
  la riproduzione prosegue dall'inizio senza fermarsi.
- **REW** / **FF** (Maiusc+←/→) avvolgono a velocità 8×. Lo stesso tasto
  di nuovo, oppure **STOP**, fermano il nastro dove si trova.
- Un clic sulla forma d'onda sposta il cursore, anche in riproduzione.
  ←/→ spostano di un secondo, Inizio/Fine vanno all'inizio o alla fine.
- REC ferma sempre prima la riproduzione, così *Ciò che senti* non registra
  il Recorder stesso.

## Aprire un file audio

Premi il pulsante **Apri** (icona cartella aperta). Puoi anche usare
`falcorecorder FILE`, oppure **Apri con → FalcoRecorder** in File.
Formati: WAV (PCM 16/24/32 bit o float), MP3, FLAC, Ogg Vorbis, M4A/AAC,
ALAC, AIFF, audio MKV/WebM.

I file compressi vengono convertiti in un WAV temporaneo in
`~/.cache/falcorecorder/decoded`, rimosso quando il file non è più mostrato.
**Il file aperto non viene mai modificato.**

## Selezionare, tagliare, annullare

- **Trascina** sulla forma d'onda per selezionare. **Maiusc+clic** estende la
  selezione.
- **TAGLIA** (Canc o Ctrl+X) toglie la selezione. **ANNULLA** (Ctrl+Z) la
  rimette, un passo alla volta.
- I tagli non sono distruttivi: il file registrato resta intero, mentre
  ascolti e vedi la versione tagliata. **Salva con nome** la scrive in un
  nuovo file.
- Con tagli non salvati, **Nuova traccia**, **Reset** e la chiusura della
  finestra chiedono conferma.

## Salvare in WAV o MP3

Premi **Salva con nome** (icona freccia verso il basso). Il nome proposto finisce
in `.wav`:

- lascia `.wav` per una copia senza perdita, nello stesso formato
  dell'originale;
- cambialo in `.mp3` per un file MP3 (bit rate variabile, qualità V2, circa
  190 kbit/s, con durata esatta nei lettori). Le riprese con più di due
  canali vengono mixate in stereo. Le frequenze sopra 48 kHz vengono
  convertite.

L'originale non viene mai sovrascritto, a meno che tu ne scelga il nome e
confermi. Dopo un salvataggio in WAV il nuovo file diventa la ripresa
corrente. Dopo un salvataggio in MP3 ascolto e modifiche proseguono sul WAV,
così un salvataggio successivo non perde qualità.

## Muoversi nella forma d'onda

- **Rotella del mouse** sulla forma d'onda: zoom attorno al puntatore.
  **Maiusc+rotella** scorre. **+** / **−** e i tasti ZOOM ingrandiscono
  attorno al cursore o alla selezione.
- La **panoramica** sotto la forma d'onda mostra tutta la ripresa: clic o
  trascina per saltare.
- La **barra di scorrimento** in basso percorre tutta la ripresa a qualsiasi
  zoom. La maniglia è la parte visibile sullo schermo.
- **Tasto destro** sulla forma d'onda: menu con tutti i comandi di trasporto,
  vista e modifica.

## Nuova traccia e Reset

- **Nuova traccia** (barra in alto, Ctrl+N) svuota lo schermo e lascia il
  file nella sua cartella.
- **RESET** offre **Togli** (la ripresa esce dallo schermo e il file resta)
  oppure **Sposta nel Cestino** (il file si può ancora ripristinare da
  lì). FalcoRecorder non cancella mai un file definitivamente.

## Tastiera

| Tasto | Azione |
| --- | --- |
| R | Registra / ferma la registrazione |
| Spazio | Play / pausa |
| Esc | Stop |
| Maiusc+← / Maiusc+→ | Riavvolgi / avanti veloce |
| ← / → | Sposta di un secondo |
| Inizio / Fine | Inizio (la riproduzione continua) / fine |
| + / − | Zoom avanti / indietro |
| Canc, Ctrl+X | Taglia la selezione |
| Ctrl+Z | Annulla |
| Ctrl+N | Nuova traccia |

## Controlli di tono

Il pannello sotto il contatore ha due serie di manopole, **EQ REC** ed
**EQ PLAY**: **BASSI** (100 Hz), **MEDI** (1 kHz) e **ALTI** (8 kHz), ciascuna
da −12 a +12 dB.

- Trascina una manopola in su o in giù, oppure usa la rotella del mouse o
  le frecce. Un doppio clic la riporta a 0.
- **ON** attiva o esclude una serie senza perdere le regolazioni;
  **PIATTO** riporta le sue tre bande a 0 dB.
- **EQ REC** entra nel file registrato e non si può togliere dopo. Il meter
  di livello mostra il risultato.
- **EQ PLAY** cambia solo ciò che senti, non il file né ciò che scrive Salva
  con nome.
- Nascondi il pannello con la sua **×**, con **EQ** in alto o da
  **Impostazioni**. Le regolazioni restano attive anche col pannello
  nascosto. Regolazioni e visibilità del pannello vengono ricordate alla
  chiusura del programma.

## Icona nella barra in alto

Mentre FalcoRecorder è aperto, la sua icona è nella barra in alto, come per
FalcoMixer. Un clic porta la finestra in primo piano; il menu ha **Mostra
FalcoRecorder** ed **Esci**. Esci chiude il programma come il pulsante di
chiusura della finestra: una registrazione viene conclusa correttamente e
per i tagli non salvati viene chiesta conferma. Su GNOME l'icona richiede
l'estensione AppIndicator, attiva di serie su Fedora.

## Lingua

L'ingranaggio apre le impostazioni: **Auto · FalcoMixer** (predefinita)
segue la lingua di FalcoMixer, oppure scegli English o Italiano. Per una
sola sessione: `falcorecorder --lang it` o `--lang en`.

## Demo

`falcorecorder --demo`, oppure **Apri demo** dall'icona, mostra l'interfaccia
con **audio simulato**. Non viene registrato né salvato nulla.

## Riga di comando

```
falcorecorder [--dir CARTELLA] [--lang en|it] [--size LARGHEZZAxALTEZZA] [FILE]
falcorecorder --demo
falcorecorder --list
```

## Problemi frequenti

- **L'icona del microfono resta accesa nella barra in alto**: FalcoRecorder
  è ancora aperto, magari ridotto a icona o su un altro spazio di lavoro, con
  LIVELLO acceso. Chiudilo o spegni LIVELLO.
- **Una sorgente non è nell'elenco**: compare quando PipeWire la offre.
  Controlla con `falcorecorder --list` o `pw-cli ls Node`. Le applicazioni
  compaiono solo mentre suonano.
- **In riproduzione non si sente nulla**: si usa l'uscita predefinita.
  Controllala in Impostazioni di GNOME → Audio, oppure in FalcoMixer.
- **dnf chiede falcomixer**: installa prima FalcoMixer dalle sue
  [release](https://github.com/markhawks/FalcoMixer/releases).
