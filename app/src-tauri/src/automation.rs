//! Automazioni: profili per nome (scorciatoie, app aperte, comandi locali per
//! OBS e Stream Deck) e import/export dei profili.

use crate::AppState;
use gregcam_core::{self as core, profile::{ProfilesFile, Shortcut}, ControlId, Profile};
use serde_json::json;
use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// Carica il profilo con questo nome su ogni camera collegata che lo ha.
/// Restituisce le camere toccate e gli errori.
pub fn activate_by_name(app: &AppHandle, state: &AppState, name: &str) -> (usize, Vec<String>) {
    let cameras: HashSet<String> = core::list_cameras().unwrap_or_default().into_iter().map(|c| c.id).collect();
    let plan: Vec<(String, BTreeMap<ControlId, i64>)> = {
        let mut inner = state.0.lock().unwrap();
        let found: Vec<Profile> = inner
            .store
            .profiles
            .iter()
            .filter(|p| p.name.eq_ignore_ascii_case(name) && cameras.contains(&p.camera_id))
            .cloned()
            .collect();
        for p in &found {
            inner.active.insert(p.camera_id.clone(), p.name.clone());
        }
        found.into_iter().map(|p| (p.camera_id, p.values)).collect()
    };
    let mut errors = Vec::new();
    for (cam, values) in &plan {
        match core::apply(cam, values) {
            Ok(errs) => errors.extend(errs.into_iter().map(|(id, e)| format!("{}: {e}", id.as_str()))),
            Err(e) => errors.push(e.to_string()),
        }
    }
    if !plan.is_empty() {
        app.emit("profile-applied", ()).ok();
    }
    (plan.len(), errors)
}

/// Nomi dei profili salvati (senza ripetizioni).
pub fn profile_names(state: &AppState) -> Vec<String> {
    let inner = state.0.lock().unwrap();
    let mut names: Vec<String> = inner.store.profiles.iter().map(|p| p.name.clone()).collect();
    names.sort();
    names.dedup();
    names
}

// ---------- Scorciatoie globali ----------

/// Registra le scorciatoie; restituisce le combinazioni non registrate.
pub fn register_shortcuts(app: &AppHandle, state: &AppState, shortcuts: &[Shortcut]) -> Vec<String> {
    let gs = app.global_shortcut();
    gs.unregister_all().ok();
    let mut failed = Vec::new();
    for s in shortcuts {
        let profile = s.profile.clone();
        let st = state.clone();
        let res = gs.on_shortcut(s.accelerator.as_str(), move |app, _sc, ev| {
            if ev.state() == ShortcutState::Pressed {
                let (app, st, profile) = (app.clone(), st.clone(), profile.clone());
                std::thread::spawn(move || {
                    activate_by_name(&app, &st, &profile);
                });
            }
        });
        if res.is_err() {
            failed.push(s.accelerator.clone());
        }
    }
    failed
}

// ---------- Profilo automatico per app ----------

pub struct AppWatcher {
    sys: Option<sysinfo::System>,
    running: HashSet<String>,
}

impl AppWatcher {
    pub fn new() -> Self {
        AppWatcher { sys: sysinfo::System::new().ok(), running: HashSet::new() }
    }

    /// Da chiamare a ogni giro del guardiano: carica il profilo della regola
    /// quando la sua app passa da chiusa ad aperta.
    pub fn tick(&mut self, app: &AppHandle, state: &AppState) {
        let rules = state.0.lock().unwrap().store.settings.app_rules.clone();
        if rules.is_empty() {
            self.running.clear();
            return;
        }
        let Some(sys) = self.sys.as_mut() else { return };
        sys.refresh_processes_specifics(
            sysinfo::ProcessesToUpdate::All,
            true,
            sysinfo::ProcessRefreshKind::nothing(),
        );
        let names: Vec<String> =
            sys.processes().values().map(|p| p.name().to_string_lossy().to_lowercase()).collect();
        let mut now_running = HashSet::new();
        for rule in &rules {
            let needle = rule.app.trim().to_lowercase();
            if needle.is_empty() {
                continue;
            }
            if names.iter().any(|n| n.contains(&needle)) {
                now_running.insert(needle.clone());
                if !self.running.contains(&needle) {
                    activate_by_name(app, state, &rule.profile);
                }
            }
        }
        self.running = now_running;
    }
}

// ---------- Interfaccia di comando locale ----------

static SERVER: Mutex<Option<Arc<tiny_http::Server>>> = Mutex::new(None);

/// Avvia o ferma il server su 127.0.0.1 secondo le impostazioni.
pub fn configure_api(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let (enabled, port) = {
        let s = &state.0.lock().unwrap().store.settings;
        (s.api_enabled, s.api_port)
    };
    if let Some(old) = SERVER.lock().unwrap().take() {
        old.unblock();
    }
    if !enabled {
        return Ok(());
    }
    let server = Arc::new(
        tiny_http::Server::http(("127.0.0.1", port)).map_err(|e| format!("porta {port} non disponibile: {e}"))?,
    );
    *SERVER.lock().unwrap() = Some(server.clone());
    let (app, state) = (app.clone(), state.clone());
    std::thread::spawn(move || {
        for req in server.incoming_requests() {
            let (code, body) = handle(&app, &state, req.url());
            let header = tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json; charset=utf-8"[..]).unwrap();
            let resp = tiny_http::Response::from_string(body.to_string()).with_status_code(code).with_header(header);
            req.respond(resp).ok();
        }
    });
    Ok(())
}

fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(b);
                    i += 3;
                    continue;
                }
                out.push(b'%');
            }
            b'+' => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn handle(app: &AppHandle, state: &AppState, url: &str) -> (u16, serde_json::Value) {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let params: BTreeMap<String, String> = query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (decode(k), decode(v)))
        .collect();
    let parts: Vec<String> = path.trim_matches('/').split('/').map(decode).collect();
    match parts.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [""] | ["help"] => (
            200,
            json!({
                "app": "GregCamSettings",
                "endpoints": [
                    "GET /profiles",
                    "GET /profile/<nome>",
                    "GET /cameras",
                    "GET /set?camera=<id o nickname>&control=<controllo>&value=<valore>"
                ]
            }),
        ),
        ["profiles"] => (200, json!({ "profiles": profile_names(state) })),
        ["profile", name] => {
            let (cams, errors) = activate_by_name(app, state, name);
            if cams == 0 {
                (404, json!({ "ok": false, "error": format!("nessuna camera collegata ha il profilo \"{name}\"") }))
            } else {
                (200, json!({ "ok": errors.is_empty(), "cameras": cams, "errors": errors }))
            }
        }
        ["cameras"] => match core::list_cameras() {
            Ok(c) => (200, json!({ "cameras": crate::camera_views(state, c) })),
            Err(e) => (500, json!({ "ok": false, "error": e.to_string() })),
        },
        ["set"] => {
            let (Some(cam), Some(ctrl), Some(val)) = (params.get("camera"), params.get("control"), params.get("value"))
            else {
                return (400, json!({ "ok": false, "error": "servono camera, control e value" }));
            };
            let Some(id) = ControlId::parse(ctrl) else {
                return (400, json!({ "ok": false, "error": format!("controllo sconosciuto: {ctrl}") }));
            };
            let Ok(v) = val.parse::<i64>() else {
                return (400, json!({ "ok": false, "error": "value deve essere un numero intero" }));
            };
            let cam = state.0.lock().unwrap().store.resolve_camera(cam);
            match core::set(&cam, id, v) {
                Ok(()) => {
                    app.emit("profile-applied", ()).ok();
                    (200, json!({ "ok": true }))
                }
                Err(e) => (500, json!({ "ok": false, "error": e.to_string() })),
            }
        }
        _ => (404, json!({ "ok": false, "error": "comando sconosciuto, vedi /help" })),
    }
}

// ---------- Export / import ----------

pub fn export(state: &AppState, path: &str) -> Result<usize, String> {
    let profiles = state.0.lock().unwrap().store.profiles.clone();
    let n = profiles.len();
    let text = serde_json::to_string_pretty(&ProfilesFile::new(profiles)).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())?;
    Ok(n)
}

/// Importa i profili. Quelli di camere che su questo computer non ci sono
/// vengono assegnati a `fallback_camera` (la camera selezionata).
pub fn import(state: &AppState, path: &str, fallback_camera: Option<String>) -> Result<usize, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let file = ProfilesFile::parse(&text).map_err(|e| e.to_string())?;
    let known: HashSet<String> = core::list_cameras().unwrap_or_default().into_iter().map(|c| c.id).collect();
    let mut inner = state.0.lock().unwrap();
    let mut n = 0;
    for mut p in file.profiles {
        if !known.contains(&p.camera_id) && !inner.store.profiles.iter().any(|q| q.camera_id == p.camera_id) {
            match &fallback_camera {
                Some(c) => p.camera_id = c.clone(),
                None => continue,
            }
        }
        p.load_at_start = false;
        inner.store.upsert(p);
        n += 1;
    }
    inner.store.save().map_err(|e| e.to_string())?;
    Ok(n)
}
