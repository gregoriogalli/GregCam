// Traduzioni dell'interfaccia. Le chiavi sono il testo italiano: se manca una voce resta l'italiano.
// {0}, {1}... sono i segnaposto dei valori.

export type Lang = "it" | "en";

const EN: Record<string, string> = {
  // Controlli
  "Modo": "Mode",
  "Tempo": "Shutter",
  "Guadagno": "Gain",
  "Diaframma": "Iris",
  "Luminosità": "Brightness",
  "Contrasto": "Contrast",
  "Tinta": "Hue",
  "Saturazione": "Saturation",
  "Nitidezza": "Sharpness",
  "Gamma": "Gamma",
  "Automatico": "Automatic",
  "Temperatura": "Temperature",
  "Anti-flicker": "Anti-flicker",
  "Controluce": "Backlight",
  "Distanza": "Distance",
  "Zoom": "Zoom",
  "Orizzontale": "Pan",
  "Verticale": "Tilt",
  "Manuale": "Manual",
  "Auto": "Auto",
  "Priorità tempo": "Shutter priority",
  "Priorità diaframma": "Aperture priority",
  "Spento": "Off",
  // Gruppi
  "Esposizione": "Exposure",
  "Bilanciamento del bianco": "White balance",
  "Colore e dettaglio": "Color and detail",
  "Fuoco": "Focus",
  "Inquadratura": "Framing",
  "Luce": "Light",
  "Orizzontale e Verticale agiscono solo con lo zoom attivo.": "Pan and tilt only work when zoomed in.",
  // Schede e intestazione
  "Camera": "Camera",
  "Aggiorna elenco camere": "Refresh camera list",
  "Aggiorna": "Refresh",
  "Nickname della camera": "Camera nickname",
  "Nickname, es. Camera sinistra": "Nickname, e.g. Left camera",
  "Serve a distinguere webcam simili. Lascia vuoto per tornare al nome originale. Se la webcam non ha un numero di serie, il nickname resta legato alla porta USB.":
    "Tells similar webcams apart. Leave empty to go back to the original name. If the webcam has no serial number, the nickname stays tied to the USB port.",
  "Nickname \"{0}\" salvato": "Nickname \"{0}\" saved",
  "Nickname rimosso": "Nickname removed",
  "id o nickname": "id or nickname",
  "Immagine": "Image",
  "Ottica": "Optics",
  "Profili": "Profiles",
  "Preferenze": "Preferences",
  // Profili
  "Profilo attivo": "Active profile",
  "Profili salvati": "Saved profiles",
  "Carica": "Load",
  "Carica all'avvio e quando la camera si ricollega": "Load at startup and when the camera reconnects",
  "Aggiorna con i valori attuali": "Update with current values",
  "Elimina": "Delete",
  "Nuovo profilo": "New profile",
  "Nome, es. Studio sera": "Name, e.g. Evening studio",
  "Salva": "Save",
  "Salva i valori che la camera sta usando adesso.": "Saves the values the camera is using right now.",
  "Altre camere": "Other cameras",
  "Altra camera": "Other camera",
  "Copia da questa": "Copy from this one",
  "Collega: ogni modifica vale per tutte e due": "Link: every change applies to both",
  "I valori vengono tradotti: stessi kelvin e stessi tempi di esposizione, le altre regolazioni in proporzione rispetto al valore di fabbrica di ciascuna camera. Due sensori diversi non danno mai un'immagine identica: rifinisci a occhio.":
    "Values are translated: same kelvin and same exposure times, the other settings in proportion to each camera's factory value. Two different sensors never give an identical image: fine-tune by eye.",
  "Valori di fabbrica": "Factory values",
  "Ripristina i default della camera": "Restore the camera defaults",
  " (attivo)": " (active)",
  // Preferenze
  "Lingua": "Language",
  "Automatica (lingua del sistema)": "Automatic (system language)",
  "Avvia GregCamSettings al login": "Start GregCamSettings at login",
  "Nascondi l'icona nella barra": "Hide the menu bar / tray icon",
  "Riscrivi il profilo attivo": "Rewrite the active profile",
  "Per le camere o le app di videochiamata che riportano i valori a default. Il profilo viene comunque riscritto quando la camera si ricollega o il computer esce dallo stop.":
    "For cameras or video call apps that reset values to default. The profile is always rewritten when the camera reconnects or the computer wakes from sleep.",
  "Solo al ricollegamento e al risveglio": "Only on reconnect and wake",
  "Anche ogni 5 secondi": "Also every 5 seconds",
  "Anche ogni 30 secondi": "Also every 30 seconds",
  "Anche ogni minuto": "Also every minute",
  "Anche ogni 5 minuti": "Also every 5 minutes",
  "Leggi i valori in automatico": "Read automatic values",
  "Aggiorna i cursori dei controlli in automatico (esposizione, bianco, fuoco) con i valori che la camera sta scegliendo.":
    "Updates the sliders of automatic controls (exposure, white balance, focus) with the values the camera is choosing.",
  "Disattivato": "Off",
  "Ogni secondo": "Every second",
  "Ogni 3 secondi": "Every 3 seconds",
  "Ogni 10 secondi": "Every 10 seconds",
  "Aggiornamenti": "Updates",
  "Versione installata: -": "Installed version: -",
  "Controlla all'avvio": "Check at startup",
  "Cerca aggiornamenti": "Check for updates",
  "Installa e riavvia": "Install and restart",
  "Versione - beta": "Version - beta",
  "Supportami seguendomi su:": "Support me by following me on:",
  "È GRATIS!": "IT'S FREE!",
  // Automazioni
  "Automazioni": "Automation",
  "Scorciatoie da tastiera": "Keyboard shortcuts",
  "Funzionano anche con GregCamSettings in background. Il profilo viene caricato su tutte le camere collegate che hanno un profilo con quel nome.":
    "They work with GregCamSettings in the background too. The profile is loaded on every connected camera that has a profile with that name.",
  "Aggiungi scorciatoia": "Add shortcut",
  "Profilo automatico per app": "Automatic profile per app",
  "Quando si apre l'app indicata (basta una parte del nome, es. obs, zoom, FaceTime) GregCamSettings carica il profilo.":
    "When the app opens (part of its name is enough, e.g. obs, zoom, FaceTime) GregCamSettings loads the profile.",
  "Aggiungi regola": "Add rule",
  "Comandi per OBS e Stream Deck": "Commands for OBS and Stream Deck",
  "Accetta comandi da questo computer": "Accept commands from this computer",
  "Porta": "Port",
  "Apri questi indirizzi da Stream Deck (azione \"Sito web\" o richiesta HTTP) o da OBS (Advanced Scene Switcher):":
    "Open these addresses from Stream Deck (\"Website\" action or HTTP request) or from OBS (Advanced Scene Switcher):",
  "Premi la combinazione": "Press the key combination",
  "Rimuovi": "Remove",
  "Sera": "Evening",
  "Prima salva almeno un profilo": "Save at least one profile first",
  "Porta non valida: usa un numero tra 1024 e 65535": "Invalid port: use a number between 1024 and 65535",
  "Esporta e importa": "Export and import",
  "Esporta i profili": "Export profiles",
  "Importa profili": "Import profiles",
  "Un file con tutti i profili, da portare su un altro computer. I profili di camere che lì non ci sono vengono assegnati alla camera selezionata.":
    "One file with all profiles, to take to another computer. Profiles of cameras that are not there are assigned to the selected camera.",
  "Esportati {0} profili": "Exported {0} profiles",
  "Importati {0} profili": "Imported {0} profiles",
  // Messaggi
  "Doppio clic per il valore di fabbrica": "Double-click for the factory value",
  "Questa camera non espone controlli in questa sezione.": "This camera exposes no controls in this section.",
  "Nessuna webcam regolabile trovata. Collega una webcam USB. Su Mac la camera interna e quella dello Studio Display non espongono controlli hardware.":
    "No adjustable webcam found. Connect a USB webcam. On Mac the built-in camera and the Studio Display camera expose no hardware controls.",
  "Risoluzione massima {0}": "Maximum resolution {0}",
  "Collegata a {0}": "Linked to {0}",
  "un'altra camera": "another camera",
  "Alcuni valori non sono stati accettati: {0}": "Some values were not accepted: {0}",
  "Valori copiati": "Values copied",
  "Camere collegate: l'altra ha preso i valori di questa": "Cameras linked: the other one took this camera's values",
  "Camere scollegate": "Cameras unlinked",
  "Profilo \"{0}\" caricato": "Profile \"{0}\" loaded",
  "Profilo \"{0}\" aggiornato": "Profile \"{0}\" updated",
  "Profilo \"{0}\" eliminato": "Profile \"{0}\" deleted",
  "Profilo \"{0}\" salvato": "Profile \"{0}\" saved",
  "Valori di fabbrica ripristinati": "Factory values restored",
  "Versione installata: {0}": "Installed version: {0}",
  "Versione installata: {0} · controllo in corso...": "Installed version: {0} · checking...",
  "Versione installata: {0} · disponibile la {1}": "Installed version: {0} · {1} is available",
  "Versione installata: {0} · è la più recente": "Installed version: {0} · up to date",
  "È disponibile GregCamSettings {0}: installala da Preferenze": "GregCamSettings {0} is available: install it from Preferences",
  "Controllo aggiornamenti non riuscito: {0}": "Update check failed: {0}",
  "Scaricamento {0}%": "Downloading {0}%",
  "Scaricamento...": "Downloading...",
  "Installazione...": "Installing...",
  "Aggiornamento non riuscito: {0}": "Update failed: {0}",
  "Versione {0} - beta": "Version {0} - beta",
};

const STORE_KEY = "gregcam.lang";

export function langSetting(): "auto" | Lang {
  const v = localStorage.getItem(STORE_KEY);
  return v === "it" || v === "en" ? v : "auto";
}

export function setLangSetting(v: "auto" | Lang) {
  localStorage.setItem(STORE_KEY, v);
}

export const lang: Lang = (() => {
  const s = langSetting();
  if (s !== "auto") return s;
  return (navigator.language || "en").toLowerCase().startsWith("it") ? "it" : "en";
})();

export function t(it: string, ...args: (string | number)[]): string {
  const base = lang === "en" ? (EN[it] ?? it) : it;
  return base.replace(/\{(\d+)\}/g, (_, i) => String(args[Number(i)] ?? ""));
}

/** Traduce i testi statici della pagina (nodi di testo e attributi title, placeholder, aria-label). */
export function translatePage() {
  document.documentElement.lang = lang;
  if (lang === "it") return;
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  const nodes: Text[] = [];
  while (walker.nextNode()) nodes.push(walker.currentNode as Text);
  for (const n of nodes) {
    const raw = n.nodeValue ?? "";
    const text = raw.trim();
    if (text && EN[text]) n.nodeValue = raw.replace(text, EN[text]);
  }
  document.querySelectorAll<HTMLElement>("[title],[placeholder],[aria-label]").forEach((el) => {
    for (const attr of ["title", "placeholder", "aria-label"]) {
      const v = el.getAttribute(attr);
      if (v && EN[v]) el.setAttribute(attr, EN[v]);
    }
  });
}

// Messaggi che arrivano dal motore (Rust), in italiano.
const EN_ERRORS: [RegExp, string][] = [
  [/camera non trovata/g, "camera not found"],
  [/controllo non supportato da questa camera/g, "control not supported by this camera"],
  [/nickname già usato da un'altra camera collegata/g, "nickname already used by another connected camera"],
  [/permesso negato/g, "permission denied"],
  [/errore del sistema/g, "system error"],
  [/errore di lettura o scrittura file/g, "file read or write error"],
  [/profilo non valido/g, "invalid profile"],
  [/la camera non accetta il manuale per (\S+)/g, "the camera does not accept manual mode for $1"],
  [/la camera ha ignorato il valore di (\S+) e resta in automatico/g, "the camera ignored the value of $1 and stays in automatic"],
  [/Camera collegata:/g, "Linked camera:"],
  [/Il profilo ha bisogno di un nome/g, "The profile needs a name"],
  [/Profilo non trovato/g, "Profile not found"],
  [/scorciatoia non disponibile/g, "shortcut not available"],
  [/porta (\d+) non disponibile/g, "port $1 not available"],
  [/file non riconosciuto: non è un file di profili GregCamSettings/g, "unrecognized file: not a GregCamSettings profiles file"],
];

export function tError(msg: string): string {
  if (lang === "it") return msg;
  return EN_ERRORS.reduce((m, [re, en]) => m.replace(re, en), msg);
}
