//! GregCam: comandi esposti all'interfaccia e "guardiano" in background che
//! riapplica i profili quando la camera ricompare, il computer si risveglia o
//! scatta il timer di riscrittura.

use gregcam_core::{self as core, profile::Settings, CameraInfo, ControlId, ControlInfo, Profile, ProfileStore};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};

#[derive(Default)]
struct Inner {
    store: ProfileStore,
    /// Profilo attivo per camera: quello da riapplicare.
    active: HashMap<String, String>,
}

#[derive(Clone)]
struct AppState(Arc<Mutex<Inner>>);

type CmdResult<T> = Result<T, String>;

fn err(e: impl ToString) -> String {
    e.to_string()
}

/// Esegue una chiamata all'hardware fuori dal thread dell'interfaccia.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> core::Result<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?.map_err(err)
}

#[tauri::command]
async fn list_cameras() -> CmdResult<Vec<CameraInfo>> {
    blocking(core::list_cameras).await
}

#[tauri::command]
async fn get_controls(camera_id: String) -> CmdResult<Vec<ControlInfo>> {
    blocking(move || core::controls(&camera_id)).await
}

#[tauri::command]
async fn set_control(camera_id: String, control: ControlId, value: i64) -> CmdResult<()> {
    blocking(move || core::set(&camera_id, control, value)).await
}

/// Riporta tutti i controlli ai valori di fabbrica della camera.
#[tauri::command]
async fn reset_defaults(camera_id: String) -> CmdResult<Vec<String>> {
    blocking(move || {
        let defaults: BTreeMap<ControlId, i64> = core::controls(&camera_id)?
            .into_iter()
            .map(|c| (c.id, c.default_value()))
            .collect();
        let errors = core::apply(&camera_id, &defaults)?;
        Ok(errors.into_iter().map(|(id, e)| format!("{}: {e}", id.as_str())).collect())
    })
    .await
}

#[derive(Serialize)]
struct ProfilesView {
    profiles: Vec<Profile>,
    active: Option<String>,
}

#[tauri::command]
fn list_profiles(state: State<AppState>, camera_id: String) -> ProfilesView {
    let inner = state.0.lock().unwrap();
    ProfilesView {
        profiles: inner.store.for_camera(&camera_id).cloned().collect(),
        active: inner.active.get(&camera_id).cloned(),
    }
}

/// Salva i valori attuali della camera come profilo (nuovo o aggiornato).
#[tauri::command]
async fn save_profile(state: State<'_, AppState>, camera_id: String, name: String) -> CmdResult<()> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Il profilo ha bisogno di un nome".into());
    }
    let cam = camera_id.clone();
    let values: BTreeMap<ControlId, i64> = blocking(move || core::controls(&cam))
        .await?
        .into_iter()
        .filter(|c| !c.read_only)
        .map(|c| (c.id, c.value))
        .collect();
    let mut inner = state.0.lock().unwrap();
    let load_at_start = inner
        .store
        .for_camera(&camera_id)
        .any(|p| p.name == name && p.load_at_start);
    inner.store.upsert(Profile { name: name.clone(), camera_id: camera_id.clone(), values, load_at_start });
    inner.active.insert(camera_id, name);
    inner.store.save().map_err(err)
}

#[tauri::command]
fn delete_profile(state: State<AppState>, camera_id: String, name: String) -> CmdResult<()> {
    let mut inner = state.0.lock().unwrap();
    inner.store.remove(&camera_id, &name);
    if inner.active.get(&camera_id) == Some(&name) {
        inner.active.remove(&camera_id);
    }
    inner.store.save().map_err(err)
}

#[tauri::command]
async fn apply_profile(state: State<'_, AppState>, camera_id: String, name: String) -> CmdResult<Vec<String>> {
    let profile = {
        let mut inner = state.0.lock().unwrap();
        let p = inner
            .store
            .for_camera(&camera_id)
            .find(|p| p.name == name)
            .cloned()
            .ok_or("Profilo non trovato")?;
        inner.active.insert(camera_id.clone(), name);
        p
    };
    blocking(move || {
        let errors = core::apply(&camera_id, &profile.values)?;
        Ok(errors.into_iter().map(|(id, e)| format!("{}: {e}", id.as_str())).collect())
    })
    .await
}

#[tauri::command]
fn set_startup_profile(state: State<AppState>, camera_id: String, name: Option<String>) -> CmdResult<()> {
    let mut inner = state.0.lock().unwrap();
    inner.store.set_load_at_start(&camera_id, name.as_deref());
    inner.store.save().map_err(err)
}

#[tauri::command]
fn get_settings(state: State<AppState>) -> Settings {
    state.0.lock().unwrap().store.settings.clone()
}

#[tauri::command]
fn set_settings(app: AppHandle, state: State<AppState>, settings: Settings) -> CmdResult<()> {
    let mut inner = state.0.lock().unwrap();
    inner.store.settings = settings.clone();
    if let Some(tray) = app.tray_by_id("main") {
        tray.set_visible(!settings.hide_tray_icon).ok();
    }
    inner.store.save().map_err(err)
}

/// Il guardiano: ogni 2 secondi controlla le camere collegate.
/// - camera appena comparsa: applica il profilo d'avvio (o quello attivo);
/// - salto nel tempo (il computer dormiva): riapplica a tutte;
/// - timer di riscrittura scaduto: riapplica il profilo attivo.
fn spawn_watcher(app: AppHandle, state: AppState) {
    std::thread::spawn(move || {
        let tick = Duration::from_secs(2);
        let mut known: HashSet<String> = HashSet::new();
        let mut last_tick = Instant::now();
        let mut last_rewrite = Instant::now();
        let mut first = true;
        loop {
            let now = Instant::now();
            let woke_up = now.duration_since(last_tick) > tick * 5;
            last_tick = now;

            let Ok(cameras) = core::list_cameras() else {
                std::thread::sleep(tick);
                continue;
            };
            let current: HashSet<String> = cameras.iter().map(|c| c.id.clone()).collect();
            if current != known && !first {
                app.emit("cameras-changed", ()).ok();
            }

            let (rewrite_secs, plan) = {
                let mut inner = state.0.lock().unwrap();
                let rewrite_secs = inner.store.settings.rewrite_interval_secs;
                let rewrite_due = rewrite_secs > 0 && now.duration_since(last_rewrite).as_secs() >= rewrite_secs;
                let mut plan: Vec<(String, BTreeMap<ControlId, i64>)> = Vec::new();
                for cam in &current {
                    let appeared = !known.contains(cam);
                    if !(appeared || woke_up || rewrite_due) {
                        continue;
                    }
                    let name = match inner.active.get(cam) {
                        Some(n) => Some(n.clone()),
                        None => inner.store.startup_profile(cam).map(|p| p.name.clone()),
                    };
                    let Some(name) = name else { continue };
                    let found = inner.store.for_camera(cam).find(|p| p.name == name).cloned();
                    if let Some(p) = found {
                        inner.active.insert(cam.clone(), name);
                        plan.push((cam.clone(), p.values));
                    }
                }
                (if rewrite_due { Some(rewrite_secs) } else { None }, plan)
            };
            if rewrite_secs.is_some() {
                last_rewrite = now;
            }
            let applied = !plan.is_empty();
            for (cam, values) in plan {
                // Alcune camere accettano i comandi solo dopo un attimo dal collegamento.
                if !known.contains(&cam) && !first {
                    std::thread::sleep(Duration::from_millis(800));
                }
                core::apply(&cam, &values).ok();
            }
            if applied {
                app.emit("profile-applied", ()).ok();
            }
            known = current;
            first = false;
            std::thread::sleep(tick);
        }
    });
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        w.show().ok();
        w.unminimize().ok();
        w.set_focus().ok();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let store = ProfileStore::load().unwrap_or_default();
    let state = AppState(Arc::new(Mutex::new(Inner { store, active: HashMap::new() })));

    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .manage(state.clone())
        .invoke_handler(tauri::generate_handler![
            list_cameras,
            get_controls,
            set_control,
            reset_defaults,
            list_profiles,
            save_profile,
            delete_profile,
            apply_profile,
            set_startup_profile,
            get_settings,
            set_settings,
        ])
        .setup(move |app| {
            let open = MenuItem::with_id(app, "open", "Apri GregCam", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Esci", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;
            let hide_icon = state.0.lock().unwrap().store.settings.hide_tray_icon;
            let tray = TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().cloned().expect("icona mancante"))
                .tooltip("GregCam")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        show_main(tray.app_handle());
                    }
                })
                .build(app)?;
            tray.set_visible(!hide_icon).ok();

            // Avviata al login: parte nascosta, lavora solo il guardiano.
            if std::env::args().any(|a| a == "--hidden") {
                if let Some(w) = app.get_webview_window("main") {
                    w.hide().ok();
                }
            }
            spawn_watcher(app.handle().clone(), state.clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            // Chiudere la finestra la nasconde: l'app resta nella barra per riapplicare i profili.
            if let WindowEvent::CloseRequested { api, .. } = event {
                window.hide().ok();
                api.prevent_close();
            }
        })
        .run(tauri::generate_context!())
        .expect("errore all'avvio di GregCam");
}
