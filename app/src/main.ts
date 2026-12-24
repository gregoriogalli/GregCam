import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { disable, enable, isEnabled } from "@tauri-apps/plugin-autostart";
import { getVersion } from "@tauri-apps/api/app";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { openUrl } from "@tauri-apps/plugin-opener";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { lang, langSetting, setLangSetting, t, tError, translatePage } from "./i18n";

type ControlId =
  | "auto_exposure_mode" | "exposure_time" | "gain" | "iris"
  | "brightness" | "contrast" | "hue" | "saturation" | "sharpness" | "gamma"
  | "white_balance_auto" | "white_balance_temperature"
  | "power_line_frequency" | "backlight_compensation"
  | "focus_auto" | "focus" | "zoom" | "pan" | "tilt";

type Kind =
  | { type: "range"; min: number; max: number; step: number; default: number }
  | { type: "bool"; default: boolean }
  | { type: "menu"; options: { value: number; key: string }[]; default: number };

interface Control {
  id: ControlId;
  kind: Kind;
  value: number;
  unit: "hundred_microseconds" | "log2_seconds" | "kelvin" | null;
  read_only: boolean;
}
interface Camera { id: string; name: string; nickname: string | null; vendor_id: number | null; product_id: number | null }
interface Profile { name: string; camera_id: string; values: Record<string, number>; load_at_start: boolean }
interface Shortcut { accelerator: string; profile: string }
interface AppRule { app: string; profile: string }
interface Settings {
  rewrite_interval_secs: number;
  read_auto_interval_secs: number;
  hide_tray_icon: boolean;
  linked_cameras: [string, string] | null;
  shortcuts: Shortcut[];
  app_rules: AppRule[];
  api_enabled: boolean;
  api_port: number;
}
interface VideoMode { width: number; height: number; fps: number | null; format: string }

const LABELS: Record<ControlId, string> = {
  auto_exposure_mode: "Modo",
  exposure_time: "Tempo",
  gain: "Guadagno",
  iris: "Diaframma",
  brightness: "Luminosità",
  contrast: "Contrasto",
  hue: "Tinta",
  saturation: "Saturazione",
  sharpness: "Nitidezza",
  gamma: "Gamma",
  white_balance_auto: "Automatico",
  white_balance_temperature: "Temperatura",
  power_line_frequency: "Anti-flicker",
  backlight_compensation: "Controluce",
  focus_auto: "Automatico",
  focus: "Distanza",
  zoom: "Zoom",
  pan: "Orizzontale",
  tilt: "Verticale",
};

const OPTION_LABELS: Record<string, string> = {
  manual: "Manuale",
  auto: "Auto",
  shutter_priority: "Priorità tempo",
  aperture_priority: "Priorità diaframma",
  disabled: "Spento",
  "50hz": "50 Hz",
  "60hz": "60 Hz",
};

/** Gruppi dei pannelli: [scheda, titolo, controlli]. */
const GROUPS: [string, string, ControlId[]][] = [
  ["image", "Esposizione", ["auto_exposure_mode", "exposure_time", "gain", "iris"]],
  ["image", "Bilanciamento del bianco", ["white_balance_auto", "white_balance_temperature"]],
  ["image", "Colore e dettaglio", ["brightness", "contrast", "saturation", "hue", "sharpness", "gamma"]],
  ["optics", "Fuoco", ["focus_auto", "focus"]],
  ["optics", "Inquadratura", ["zoom", "pan", "tilt"]],
  ["optics", "Luce", ["power_line_frequency", "backlight_compensation"]],
];

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const cameraSelect = $<HTMLSelectElement>("camera");
const status = $("status");

let cameras: Camera[] = [];
let controls: Control[] = [];
let settings: Settings = {
  rewrite_interval_secs: 0,
  read_auto_interval_secs: 0,
  hide_tray_icon: false,
  linked_cameras: null,
  shortcuts: [],
  app_rules: [],
  api_enabled: false,
  api_port: 47800,
};
let readAutoTimer: number | undefined;
let statusTimer: number | undefined;

function say(msg: string, isError = false) {
  status.textContent = isError ? tError(msg) : msg;
  status.classList.toggle("error", isError);
  clearTimeout(statusTimer);
  statusTimer = window.setTimeout(() => (status.textContent = ""), isError ? 8000 : 3000);
}

const currentCamera = () => cameraSelect.value;

/** Nickname e nome originale; senza nickname, le camere con lo stesso nome vengono numerate. */
function cameraLabel(c: Camera): string {
  if (c.nickname) return `${c.nickname} (${c.name})`;
  const same = cameras.filter((x) => x.name === c.name);
  return same.length > 1 ? `${c.name} #${same.indexOf(c) + 1}` : c.name;
}

function cameraOption(c: Camera): HTMLOptionElement {
  const o = document.createElement("option");
  o.value = c.id;
  o.textContent = cameraLabel(c);
  return o;
}

function formatValue(c: Control, v: number): string {
  switch (c.unit) {
    case "hundred_microseconds": {
      const s = v / 10000;
      return s >= 1 ? `${s.toFixed(1)} s` : `1/${Math.round(1 / s)} s`;
    }
    case "log2_seconds": {
      const s = Math.pow(2, v);
      return s >= 1 ? `${s} s` : `1/${Math.round(1 / s)} s`;
    }
    case "kelvin":
      return `${v} K`;
    default:
      return String(v);
  }
}

/** True se il controllo manuale e governato da un automatico acceso. */
function lockedByAuto(id: ControlId): boolean {
  const find = (x: ControlId) => controls.find((c) => c.id === x);
  if (id === "exposure_time" || id === "iris") {
    const ae = find("auto_exposure_mode");
    if (!ae || ae.kind.type !== "menu") return false;
    const key = ae.kind.options.find((o) => o.value === ae.value)?.key;
    if (key === "auto") return true;
    if (id === "exposure_time" && key === "aperture_priority") return true;
    if (id === "iris" && key === "shutter_priority") return true;
    return false;
  }
  if (id === "white_balance_temperature") return (find("white_balance_auto")?.value ?? 0) !== 0;
  if (id === "focus") return (find("focus_auto")?.value ?? 0) !== 0;
  return false;
}

async function write(c: Control, value: number) {
  try {
    const warning = await invoke<string | null>("set_control", { cameraId: currentCamera(), control: c.id, value });
    c.value = value;
    if (warning) say(warning, true);
    if (c.id === "auto_exposure_mode" || c.id === "white_balance_auto" || c.id === "focus_auto") {
      await loadControls(); // cambia cosa e modificabile
    }
  } catch (e) {
    say(`${t(LABELS[c.id])}: ${e}`, true);
  }
}

function renderControl(c: Control): HTMLElement {
  const row = document.createElement("div");
  row.className = "control";
  const label = document.createElement("label");
  label.textContent = t(LABELS[c.id]);
  row.append(label);
  const disabled = c.read_only || lockedByAuto(c.id);

  if (c.kind.type === "range") {
    const k = c.kind;
    const input = document.createElement("input");
    input.type = "range";
    input.min = String(k.min);
    input.max = String(k.max);
    input.step = String(k.step);
    input.value = String(c.value);
    input.disabled = disabled;
    const out = document.createElement("output");
    out.textContent = formatValue(c, c.value);
    let pending: number | undefined;
    input.addEventListener("input", () => {
      const v = Number(input.value);
      out.textContent = formatValue(c, v);
      clearTimeout(pending);
      pending = window.setTimeout(() => write(c, v), 40);
    });
    input.addEventListener("dblclick", () => {
      input.value = String(k.default);
      out.textContent = formatValue(c, k.default);
      write(c, k.default);
    });
    input.title = t("Doppio clic per il valore di fabbrica");
    input.dataset.control = c.id;
    row.append(input, out);
  } else if (c.kind.type === "bool") {
    const input = document.createElement("input");
    input.type = "checkbox";
    input.className = "switch";
    input.checked = c.value !== 0;
    input.disabled = c.read_only;
    input.addEventListener("change", () => write(c, input.checked ? 1 : 0));
    row.append(input);
  } else {
    const seg = document.createElement("div");
    seg.className = "segmented";
    for (const o of c.kind.options) {
      const b = document.createElement("button");
      b.textContent = OPTION_LABELS[o.key] ? t(OPTION_LABELS[o.key]) : o.key;
      b.classList.toggle("on", o.value === c.value);
      b.disabled = c.read_only;
      b.addEventListener("click", () => write(c, o.value));
      seg.append(b);
    }
    row.append(seg);
  }
  return row;
}

function renderControls() {
  for (const tab of ["image", "optics"]) $(tab).replaceChildren();
  for (const [tab, title, ids] of GROUPS) {
    const items = ids.map((id) => controls.find((c) => c.id === id)).filter((c): c is Control => !!c);
    if (!items.length) continue;
    const card = document.createElement("div");
    card.className = "card";
    const h = document.createElement("h2");
    h.textContent = t(title);
    card.append(h, ...items.map(renderControl));
    // Su molte camere pan e tilt sono digitali: con lo zoom al minimo non si vede nessun effetto.
    if (items.some((c) => c.id === "zoom") && items.some((c) => c.id === "pan" || c.id === "tilt")) {
      const hint = document.createElement("p");
      hint.className = "hint";
      hint.textContent = t("Orizzontale e Verticale agiscono solo con lo zoom attivo.");
      card.append(hint);
    }
    $(tab).append(card);
  }
  for (const tab of ["image", "optics"]) {
    if (!$(tab).children.length) {
      const p = document.createElement("p");
      p.className = "hint";
      p.textContent = t("Questa camera non espone controlli in questa sezione.");
      $(tab).append(p);
    }
  }
}

async function loadControls() {
  if (!currentCamera()) return;
  try {
    controls = await invoke<Control[]>("get_controls", { cameraId: currentCamera() });
    renderControls();
  } catch (e) {
    controls = [];
    renderControls();
    say(String(e), true);
  }
}

/** Aggiorna solo i cursori bloccati dall'automatico, senza ridisegnare. */
async function refreshAutoValues() {
  if (!currentCamera() || document.hidden) return;
  try {
    const fresh = await invoke<Control[]>("get_controls", { cameraId: currentCamera() });
    for (const f of fresh) {
      const c = controls.find((x) => x.id === f.id);
      if (!c || !lockedByAuto(c.id)) continue;
      c.value = f.value;
      const input = document.querySelector<HTMLInputElement>(`input[data-control="${c.id}"]`);
      if (input) {
        input.value = String(f.value);
        const out = input.nextElementSibling;
        if (out) out.textContent = formatValue(c, f.value);
      }
    }
  } catch {
    /* la camera puo essere stata scollegata: ci pensa il guardiano */
  }
}

async function loadCameras() {
  const previous = currentCamera();
  try {
    cameras = await invoke<Camera[]>("list_cameras");
  } catch (e) {
    cameras = [];
    say(String(e), true);
  }
  cameraSelect.replaceChildren(...cameras.map(cameraOption));
  $<HTMLButtonElement>("nickname-edit").disabled = cameras.length === 0;
  const empty = $("empty");
  empty.hidden = cameras.length > 0;
  empty.textContent =
    t("Nessuna webcam regolabile trovata. Collega una webcam USB. Su Mac la camera interna e quella dello Studio Display non espongono controlli hardware.");
  document.querySelectorAll<HTMLElement>(".tab").forEach((t) => (t.style.display = cameras.length ? "" : "none"));
  if (cameras.some((c) => c.id === previous)) cameraSelect.value = previous;
  await onCameraChanged();
}

/** Camera di cui si sta scrivendo il nickname, null se il campo e chiuso. */
let editingNickname: string | null = null;

function showNicknameForm(cameraId: string | null) {
  editingNickname = cameraId;
  $("nickname-form").hidden = !cameraId;
  $("nickname-edit").setAttribute("aria-expanded", String(!!cameraId));
  if (!cameraId) return;
  const input = $<HTMLInputElement>("nickname");
  input.value = cameras.find((c) => c.id === cameraId)?.nickname ?? "";
  input.focus();
}

function wireNickname() {
  $("nickname-edit").addEventListener("click", () => showNicknameForm(editingNickname ? null : currentCamera() || null));
  $("nickname").addEventListener("keydown", (e) => {
    if (e.key === "Escape") showNicknameForm(null);
  });
  $("nickname-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const nickname = $<HTMLInputElement>("nickname").value.trim();
    try {
      await invoke("set_nickname", { cameraId: editingNickname, nickname });
      showNicknameForm(null);
      await loadCameras();
      say(nickname ? t('Nickname "{0}" salvato', nickname) : t("Nickname rimosso"));
    } catch (err) {
      say(String(err), true);
    }
  });
}

async function onCameraChanged() {
  if (editingNickname !== currentCamera()) showNicknameForm(null);
  renderOtherCameras();
  await Promise.all([loadControls(), loadProfiles(), loadCameraInfo()]);
}

function resolutionClass(w: number, h: number): string {
  const short = Math.min(w, h);
  const long = Math.max(w, h);
  if (long >= 7680) return "8K";
  if (long >= 5120) return "5K";
  if (long >= 3840) return "4K";
  if (long >= 2560) return "2K";
  if (short >= 1080) return "Full HD";
  if (short >= 720) return "HD";
  return "";
}

function modeLabel(m: VideoMode): string {
  const cls = resolutionClass(m.width, m.height);
  const fps = m.fps ? ` · ${Math.round(m.fps)} fps` : "";
  const fmt = m.format ? ` (${m.format})` : "";
  return `${m.width}×${m.height}${cls ? ` (${cls})` : ""}${fps}${fmt}`;
}

async function loadCameraInfo() {
  const info = $("camera-info");
  info.textContent = "";
  if (!currentCamera()) return;
  const parts: string[] = [];
  try {
    const modes = await invoke<VideoMode[]>("get_video_modes", { cameraId: currentCamera() });
    if (modes.length) {
      const area = (m: VideoMode) => m.width * m.height;
      const best = modes.reduce((a, b) => (area(b) > area(a) || (area(b) === area(a) && (b.fps ?? 0) > (a.fps ?? 0)) ? b : a));
      parts.push(t("Risoluzione massima {0}", modeLabel(best)));
      info.title = [...new Set(modes.map(modeLabel))].join("\n");
    }
  } catch {
    /* non tutte le camere dichiarano i formati */
  }
  const partner = linkedPartner();
  if (partner) {
    const linked = cameras.find((c) => c.id === partner);
    parts.push(t("Collegata a {0}", linked ? cameraLabel(linked) : t("un'altra camera")));
  }
  info.textContent = parts.join(" · ");
}

function linkedPartner(): string | null {
  const l = settings.linked_cameras;
  if (!l) return null;
  if (l[0] === currentCamera()) return l[1];
  if (l[1] === currentCamera()) return l[0];
  return null;
}

function renderOtherCameras() {
  const card = $("other-cameras");
  const others = cameras.filter((c) => c.id !== currentCamera());
  card.hidden = others.length === 0;
  const select = $<HTMLSelectElement>("other-camera");
  const keep = select.value;
  select.replaceChildren(...others.map(cameraOption));
  const partner = linkedPartner();
  if (partner && others.some((c) => c.id === partner)) select.value = partner;
  else if (others.some((c) => c.id === keep)) select.value = keep;
  $<HTMLInputElement>("link-cameras").checked = !!partner && select.value === partner;
}

async function loadProfiles() {
  const list = $<HTMLSelectElement>("profile-list");
  if (!currentCamera()) return list.replaceChildren();
  const view = await invoke<{ profiles: Profile[]; active: string | null }>("list_profiles", {
    cameraId: currentCamera(),
  });
  list.replaceChildren(
    ...view.profiles.map((p) => {
      const o = document.createElement("option");
      o.value = p.name;
      o.textContent = p.name + (p.name === view.active ? t(" (attivo)") : "");
      return o;
    }),
  );
  if (view.active) list.value = view.active;
  const selected = view.profiles.find((p) => p.name === list.value);
  $<HTMLInputElement>("profile-startup").checked = !!selected?.load_at_start;
  for (const id of ["profile-apply", "profile-update", "profile-delete", "profile-startup"]) {
    $<HTMLButtonElement>(id).disabled = view.profiles.length === 0;
  }
  const names = await invoke<string[]>("all_profile_names").catch(() => profileNames);
  if (names.join("\n") !== profileNames.join("\n")) await loadAutomations();
}

function reportErrors(errors: string[], ok: string) {
  if (errors.length) say(t("Alcuni valori non sono stati accettati: {0}", errors.join("; ")), true);
  else say(ok);
}

function wire() {
  document.querySelectorAll<HTMLButtonElement>("#tabs button").forEach((b) =>
    b.addEventListener("click", () => {
      document.querySelectorAll("#tabs button").forEach((x) => x.classList.toggle("active", x === b));
      document.querySelectorAll(".tab").forEach((t) => t.classList.toggle("active", t.id === b.dataset.tab));
    }),
  );
  cameraSelect.addEventListener("change", onCameraChanged);
  $<HTMLSelectElement>("other-camera").addEventListener("change", renderOtherCameras);
  $("copy-from").addEventListener("click", async () => {
    const from = $<HTMLSelectElement>("other-camera").value;
    try {
      const errors = await invoke<string[]>("copy_from", { from, to: currentCamera() });
      reportErrors(errors, t("Valori copiati"));
      await loadControls();
    } catch (e) {
      say(String(e), true);
    }
  });
  $<HTMLInputElement>("link-cameras").addEventListener("change", async (ev) => {
    const on = (ev.target as HTMLInputElement).checked;
    const other = $<HTMLSelectElement>("other-camera").value;
    try {
      const errors = await invoke<string[]>("set_link", { cameraId: currentCamera(), other: on ? other : null });
      settings.linked_cameras = on ? [currentCamera(), other] : null;
      reportErrors(errors, on ? t("Camere collegate: l'altra ha preso i valori di questa") : t("Camere scollegate"));
      await loadCameraInfo();
    } catch (e) {
      say(String(e), true);
    }
  });
  $("refresh").addEventListener("click", loadCameras);

  const list = $<HTMLSelectElement>("profile-list");
  list.addEventListener("change", loadProfilesStartupOnly);
  $("profile-apply").addEventListener("click", async () => {
    try {
      const errors = await invoke<string[]>("apply_profile", { cameraId: currentCamera(), name: list.value });
      reportErrors(errors, t('Profilo "{0}" caricato', list.value));
      await Promise.all([loadControls(), loadProfiles()]);
    } catch (e) {
      say(String(e), true);
    }
  });
  $("profile-update").addEventListener("click", async () => {
    try {
      await invoke("save_profile", { cameraId: currentCamera(), name: list.value });
      say(t('Profilo "{0}" aggiornato', list.value));
      await loadProfiles();
    } catch (e) {
      say(String(e), true);
    }
  });
  $("profile-delete").addEventListener("click", async () => {
    const name = list.value;
    try {
      await invoke("delete_profile", { cameraId: currentCamera(), name });
      say(t('Profilo "{0}" eliminato', name));
      await loadProfiles();
    } catch (e) {
      say(String(e), true);
    }
  });
  $<HTMLInputElement>("profile-startup").addEventListener("change", async (ev) => {
    const on = (ev.target as HTMLInputElement).checked;
    await invoke("set_startup_profile", { cameraId: currentCamera(), name: on ? list.value : null });
    await loadProfiles();
  });
  $("profile-save").addEventListener("click", async () => {
    const input = $<HTMLInputElement>("profile-name");
    try {
      await invoke("save_profile", { cameraId: currentCamera(), name: input.value });
      say(t('Profilo "{0}" salvato', input.value.trim()));
      input.value = "";
      await loadProfiles();
    } catch (e) {
      say(String(e), true);
    }
  });
  $("reset-defaults").addEventListener("click", async () => {
    try {
      reportErrors(await invoke<string[]>("reset_defaults", { cameraId: currentCamera() }), t("Valori di fabbrica ripristinati"));
      await loadControls();
    } catch (e) {
      say(String(e), true);
    }
  });

  const saveSettings = async () => {
    await invoke("set_settings", { settings }).catch((e) => say(String(e), true));
    scheduleReadAuto();
  };
  const rewrite = $<HTMLSelectElement>("pref-rewrite");
  const readAuto = $<HTMLSelectElement>("pref-readauto");
  const hideTray = $<HTMLInputElement>("pref-hide-tray");
  rewrite.addEventListener("change", () => ((settings.rewrite_interval_secs = Number(rewrite.value)), saveSettings()));
  readAuto.addEventListener("change", () => ((settings.read_auto_interval_secs = Number(readAuto.value)), saveSettings()));
  hideTray.addEventListener("change", () => ((settings.hide_tray_icon = hideTray.checked), saveSettings()));
  const autostart = $<HTMLInputElement>("pref-autostart");
  autostart.addEventListener("change", async () => {
    try {
      await (autostart.checked ? enable() : disable());
    } catch (e) {
      say(String(e), true);
      autostart.checked = !autostart.checked;
    }
  });
}

async function loadProfilesStartupOnly() {
  const list = $<HTMLSelectElement>("profile-list");
  const view = await invoke<{ profiles: Profile[] }>("list_profiles", { cameraId: currentCamera() });
  $<HTMLInputElement>("profile-startup").checked = !!view.profiles.find((p) => p.name === list.value)?.load_at_start;
}

function scheduleReadAuto() {
  clearInterval(readAutoTimer);
  if (settings.read_auto_interval_secs > 0) {
    readAutoTimer = window.setInterval(refreshAutoValues, settings.read_auto_interval_secs * 1000);
  }
}

let pendingUpdate: Update | null = null;

async function checkUpdates(manual: boolean) {
  const info = $("update-info");
  const install = $<HTMLButtonElement>("update-install");
  const current = await getVersion().catch(() => "?");
  if (manual) info.textContent = t("Versione installata: {0} · controllo in corso...", current);
  try {
    pendingUpdate = await check();
    if (pendingUpdate) {
      info.textContent = t("Versione installata: {0} · disponibile la {1}", current, pendingUpdate.version);
      install.hidden = false;
      say(t("È disponibile GregCamSettings {0}: installala da Preferenze", pendingUpdate.version));
    } else {
      info.textContent = t("Versione installata: {0} · è la più recente", current);
      install.hidden = true;
    }
  } catch (e) {
    info.textContent = t("Versione installata: {0}", current);
    if (manual) say(t("Controllo aggiornamenti non riuscito: {0}", String(e)), true);
  }
}

async function installUpdate() {
  if (!pendingUpdate) return;
  const info = $("update-info");
  const install = $<HTMLButtonElement>("update-install");
  install.disabled = true;
  let total = 0;
  let done = 0;
  try {
    await pendingUpdate.downloadAndInstall((ev) => {
      if (ev.event === "Started") total = ev.data.contentLength ?? 0;
      if (ev.event === "Progress") {
        done += ev.data.chunkLength;
        info.textContent = total ? t("Scaricamento {0}%", Math.round((done / total) * 100)) : t("Scaricamento...");
      }
      if (ev.event === "Finished") info.textContent = t("Installazione...");
    });
    await relaunch();
  } catch (e) {
    say(t("Aggiornamento non riuscito: {0}", String(e)), true);
    install.disabled = false;
  }
}

function wireUpdates() {
  const auto = $<HTMLInputElement>("pref-update-check");
  auto.checked = localStorage.getItem("gregcam.updateCheck") !== "0";
  auto.addEventListener("change", () => localStorage.setItem("gregcam.updateCheck", auto.checked ? "1" : "0"));
  $("update-check").addEventListener("click", () => checkUpdates(true));
  $("update-install").addEventListener("click", installUpdate);
  getVersion()
    .then((v) => {
      $("update-info").textContent = t("Versione installata: {0}", v);
      $("app-version").textContent = t("Versione {0} - beta", v);
    })
    .catch(() => {});
  document.querySelectorAll<HTMLAnchorElement>("a.ext").forEach((a) =>
    a.addEventListener("click", (e) => {
      e.preventDefault();
      openUrl(a.href).catch((err) => say(String(err), true));
    }),
  );
  if (auto.checked) setTimeout(() => checkUpdates(false), 3000);
}

// ---------- Automazioni ----------

let profileNames: string[] = [];

async function saveSettingsReport() {
  try {
    const problems = await invoke<string[]>("set_settings", { settings });
    if (problems.length) say(problems.join("; "), true);
  } catch (e) {
    say(String(e), true);
  }
}

/** Trasforma un tasto premuto nel formato delle scorciatoie di Tauri. */
function acceleratorFrom(e: KeyboardEvent): string | null {
  const code = e.code;
  let key: string | null = null;
  if (/^Key[A-Z]$/.test(code)) key = code.slice(3);
  else if (/^Digit[0-9]$/.test(code)) key = code.slice(5);
  else if (/^Numpad[0-9]$/.test(code)) key = "num" + code.slice(6);
  else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) key = code;
  else if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Space", "Home", "End", "PageUp", "PageDown"].includes(code)) key = code.replace("Arrow", "");
  if (!key) return null;
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Control");
  if (e.metaKey) mods.push("Super");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  const isF = /^F\d+$/.test(key);
  if (!mods.length && !isF) return null; // senza modificatori ruberebbe i tasti normali
  return [...mods, key].join("+");
}

function prettyAccelerator(a: string): string {
  const mac = navigator.platform.toLowerCase().includes("mac");
  return a
    .replace("CommandOrControl", mac ? "⌘" : "Ctrl")
    .replace("Control", mac ? "⌃" : "Ctrl")
    .replace("Super", mac ? "⌘" : "Win")
    .replace("Alt", mac ? "⌥" : "Alt")
    .replace("Shift", mac ? "⇧" : "Shift")
    .replace(/\+/g, mac ? "" : "+");
}

function profileSelect(value: string, onChange: (v: string) => void): HTMLSelectElement {
  const sel = document.createElement("select");
  const names = profileNames.includes(value) || !value ? profileNames : [value, ...profileNames];
  sel.replaceChildren(
    ...names.map((n) => {
      const o = document.createElement("option");
      o.value = n;
      o.textContent = n;
      return o;
    }),
  );
  sel.value = value || names[0] || "";
  sel.addEventListener("change", () => onChange(sel.value));
  return sel;
}

function removeButton(onClick: () => void): HTMLButtonElement {
  const b = document.createElement("button");
  b.className = "icon danger";
  b.textContent = "×";
  b.title = t("Rimuovi");
  b.addEventListener("click", onClick);
  return b;
}

function renderShortcuts() {
  const list = $("shortcut-list");
  list.replaceChildren(
    ...settings.shortcuts.map((s, i) => {
      const row = document.createElement("div");
      row.className = "row";
      const keys = document.createElement("input");
      keys.className = "keys";
      keys.readOnly = true;
      keys.value = s.accelerator ? prettyAccelerator(s.accelerator) : "";
      keys.placeholder = t("Premi la combinazione");
      keys.addEventListener("keydown", (e) => {
        e.preventDefault();
        const acc = acceleratorFrom(e);
        if (!acc) return;
        settings.shortcuts[i].accelerator = acc;
        keys.value = prettyAccelerator(acc);
        saveSettingsReport();
      });
      const sel = profileSelect(s.profile, (v) => {
        settings.shortcuts[i].profile = v;
        saveSettingsReport();
      });
      row.append(keys, sel, removeButton(() => {
        settings.shortcuts.splice(i, 1);
        renderShortcuts();
        saveSettingsReport();
      }));
      return row;
    }),
  );
}

function renderAppRules() {
  const list = $("app-rule-list");
  list.replaceChildren(
    ...settings.app_rules.map((r, i) => {
      const row = document.createElement("div");
      row.className = "row";
      const app = document.createElement("input");
      app.type = "text";
      app.className = "app";
      app.value = r.app;
      app.placeholder = "obs, zoom, FaceTime...";
      app.addEventListener("change", () => {
        settings.app_rules[i].app = app.value.trim();
        saveSettingsReport();
      });
      const sel = profileSelect(r.profile, (v) => {
        settings.app_rules[i].profile = v;
        saveSettingsReport();
      });
      row.append(app, sel, removeButton(() => {
        settings.app_rules.splice(i, 1);
        renderAppRules();
        saveSettingsReport();
      }));
      return row;
    }),
  );
}

function renderApiExamples() {
  const base = `http://127.0.0.1:${settings.api_port}`;
  const first = profileNames[0] ?? t("Sera");
  $("api-examples").textContent = [
    `${base}/profile/${encodeURIComponent(first)}`,
    `${base}/profiles`,
    `${base}/cameras`,
    `${base}/set?camera=<${t("id o nickname")}>&control=brightness&value=0`,
  ].join("\n");
  $("api-examples").style.opacity = settings.api_enabled ? "1" : "0.5";
}

async function loadAutomations() {
  profileNames = await invoke<string[]>("all_profile_names").catch(() => []);
  renderShortcuts();
  renderAppRules();
  renderApiExamples();
}

function wireAutomations() {
  $("shortcut-add").addEventListener("click", () => {
    if (!profileNames.length) return say(t("Prima salva almeno un profilo"), true);
    settings.shortcuts.push({ accelerator: "", profile: profileNames[0] });
    renderShortcuts();
  });
  $("app-rule-add").addEventListener("click", () => {
    if (!profileNames.length) return say(t("Prima salva almeno un profilo"), true);
    settings.app_rules.push({ app: "", profile: profileNames[0] });
    renderAppRules();
  });
  const enabled = $<HTMLInputElement>("api-enabled");
  const port = $<HTMLInputElement>("api-port");
  enabled.checked = settings.api_enabled;
  port.value = String(settings.api_port);
  enabled.addEventListener("change", () => {
    settings.api_enabled = enabled.checked;
    renderApiExamples();
    saveSettingsReport();
  });
  port.addEventListener("change", () => {
    const n = Number(port.value);
    if (!Number.isInteger(n) || n < 1024 || n > 65535) {
      port.value = String(settings.api_port);
      return say(t("Porta non valida: usa un numero tra 1024 e 65535"), true);
    }
    settings.api_port = n;
    renderApiExamples();
    saveSettingsReport();
  });

  $("profiles-export").addEventListener("click", async () => {
    const path = await saveDialog({ defaultPath: "gregcam-profili.json", filters: [{ name: "GregCamSettings", extensions: ["json"] }] });
    if (!path) return;
    try {
      const n = await invoke<number>("export_profiles", { path });
      say(t("Esportati {0} profili", n));
    } catch (e) {
      say(String(e), true);
    }
  });
  $("profiles-import").addEventListener("click", async () => {
    const path = await openDialog({ multiple: false, filters: [{ name: "GregCamSettings", extensions: ["json"] }] });
    if (!path || Array.isArray(path)) return;
    try {
      const n = await invoke<number>("import_profiles", { path, cameraId: currentCamera() || null });
      say(t("Importati {0} profili", n));
      await Promise.all([loadProfiles(), loadAutomations()]);
    } catch (e) {
      say(String(e), true);
    }
  });
}

function wireLanguage() {
  const sel = $<HTMLSelectElement>("pref-lang");
  sel.value = langSetting();
  sel.addEventListener("change", () => {
    setLangSetting(sel.value as "auto" | "it" | "en");
    location.reload();
  });
  invoke("set_language", { lang }).catch(() => {});
}

async function init() {
  translatePage();
  wireLanguage();
  wireUpdates();
  wire();
  wireNickname();
  settings = await invoke<Settings>("get_settings");
  $<HTMLSelectElement>("pref-rewrite").value = String(settings.rewrite_interval_secs);
  $<HTMLSelectElement>("pref-readauto").value = String(settings.read_auto_interval_secs);
  $<HTMLInputElement>("pref-hide-tray").checked = settings.hide_tray_icon;
  $<HTMLInputElement>("pref-autostart").checked = await isEnabled().catch(() => false);
  scheduleReadAuto();
  wireAutomations();
  await loadAutomations();
  await loadCameras();
  await listen("cameras-changed", loadCameras);
  await listen("profile-applied", async () => {
    await Promise.all([loadControls(), loadProfiles()]);
  });
}

init();
