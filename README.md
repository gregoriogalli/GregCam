# GregCamSettings

Regola i controlli hardware della webcam (esposizione, guadagno, fuoco, bilanciamento del bianco, anti-flicker, zoom, colore) su **macOS, Windows e Linux**. Niente anteprima video: GregCamSettings cambia i valori dentro la camera, e li vedi direttamente in FaceTime, Zoom, Meet, OBS.

<img src="docs/anteprima.png" width="300" alt="Interfaccia di GregCamSettings">

## Cosa fa

- Mostra solo i controlli che la camera supporta davvero, con unità leggibili (secondi, kelvin).
- **Nickname per camera** (pulsante ✎): per distinguere webcam uguali o simili. Vale anche nei comandi per OBS e Stream Deck (`/set?camera=Sinistra&...`).
- **Profili per camera**: salva, aggiorna, elimina, ripristina i valori di fabbrica.
- **Riapplica da solo il profilo** quando la camera si ricollega, il computer esce dallo stop o, se vuoi, a intervalli regolari, per le camere che tornano ai default.
- Legge i valori che la camera sceglie in automatico, per partire da lì e passare al manuale.
- Vive nella barra dei menu o nella tray, si avvia al login.
- **Scorciatoie da tastiera globali** per caricare un profilo (es. "Giorno", "Sera") su tutte le camere che lo hanno.
- **Profilo automatico per app**: quando si apre OBS, Zoom o FaceTime carica il profilo scelto.
- **Esporta e importa i profili** in un file, per portarli su un altro computer.
- **Comandi per OBS e Stream Deck**: un piccolo server locale, spento di default e raggiungibile solo da questo computer (`http://127.0.0.1:47800/profile/Sera`, `/profiles`, `/cameras`, `/set?camera=...&control=...&value=...`).
- Interfaccia in italiano e inglese.

## Piattaforme e limiti

| Sistema | Come parla con la camera | Camere supportate |
| --- | --- | --- |
| macOS 11+ | Richieste UVC dirette via IOKit | Webcam USB UVC. **Non** la camera interna dei Mac né quella dello Studio Display: Apple non espone controlli hardware a nessuna app. |
| Windows 10/11 | DirectShow `IAMCameraControl` e `IAMVideoProcAmp` | Webcam USB e la maggior parte delle camere interne UVC. Le camere MIPI più recenti espongono pochi controlli. |
| Linux | V4L2 | Webcam USB e camere interne UVC. L'utente deve essere nel gruppo `video`. |

## Struttura

```
crates/gregcam-core   libreria: modello dei controlli, profili, backend per sistema
  src/backend/linux.rs      V4L2
  src/backend/windows.rs    DirectShow
  src/backend/macos.rs      + native/uvc_macos.c (IOKit)
crates/gregcam-cli    comando `gregcam` per provare i backend senza interfaccia
app/                  app Tauri 2 (interfaccia in TypeScript, nessun framework)
```

## Sviluppo

Requisiti: [Rust](https://rustup.rs), Node.js 22, e su Mac Xcode o i Command Line Tools. Su Linux servono `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev`.

```sh
# prova i backend dalla riga di comando
cargo run -p gregcam-cli -- list
cargo run -p gregcam-cli -- controls 0
cargo run -p gregcam-cli -- set 0 brightness 140

# app con ricarica automatica
cd app && npm install && npm run tauri dev

# senza webcam: aggiunge una camera finta
GREGCAM_DEMO=1 npm run tauri dev
```

Le build per i tre sistemi le fa GitHub Actions a ogni push (`.github/workflows/build.yml`): gli installer sono negli artifact della run.

## Stato

Prima versione. I tre backend compilano e l'interfaccia gira con la camera dimostrativa, ma nessuno è ancora stato provato con una webcam vera.

Da fare: firma e notarizzazione Apple, firma Windows, controlli estesi per marca (LED e riduzione rumore Logitech), camera virtuale con correzioni software per la camera interna dei Mac.

## Installazione su Mac

L'app non è ancora firmata da Apple. Dopo aver trascinato GregCamSettings in Applicazioni, al primo avvio macOS la blocca: apri Impostazioni di Sistema > Privacy e sicurezza e clicca "Apri comunque". Le stesse istruzioni, in italiano e inglese, sono nel file `LEGGIMI - Installazione.txt` dentro il DMG.

**Mac installation (English):** GregCamSettings is not signed by Apple yet. After dragging it to Applications, macOS blocks the first launch: open System Settings > Privacy & Security and click "Open Anyway". The same instructions are in `LEGGIMI - Installazione.txt` inside the DMG.

## Installazione su Windows

Gli installer non sono ancora firmati (la firma SignPath è in arrivo). Se compare SmartScreen, clicca "Ulteriori informazioni" e poi "Esegui comunque". Se è attivo Smart App Control, Windows blocca l'app senza eccezioni: si può aspettare la versione firmata oppure disattivarlo temporaneamente da Sicurezza di Windows e riattivarlo dopo l'installazione. Dettagli in `LEGGIMI-Windows.txt`, allegato a ogni release.

**Windows installation (English):** installers are not signed yet. If SmartScreen appears, click "More info" and then "Run anyway". If Smart App Control is on, Windows blocks the app with no exceptions: wait for the signed version or temporarily turn it off in Windows Security and turn it back on after installing. Details in `LEGGIMI-Windows.txt`, attached to every release.

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org). Ruoli, privacy e regole: [Code signing policy](docs/CODE_SIGNING_POLICY.md).

## Privacy

GregCamSettings non raccoglie né invia dati. L'unica connessione è il controllo degli aggiornamenti sulle release di GitHub di questo repository, disattivabile in Preferenze. Il server per OBS e Stream Deck, se lo attivi, ascolta solo su 127.0.0.1 e non è raggiungibile da altri computer.

## Licenza

GregCamSettings è di Gregorio Galli ed è distribuita con licenza [Apache 2.0](LICENSE).
Chi la ridistribuisce, anche modificata, deve conservare il file [NOTICE](NOTICE) e citare Gregorio Galli come autore originale.
