//! GregCamSettings: comandi esposti all'interfaccia e "guardiano" in background che
//! riapplica i profili quando la camera ricompare, il computer si risveglia o
//! scatta il timer di riscrittura.

mod automation;

use gregcam_core::{self as core, profile::Settings, translate, CameraInfo, ControlId, ControlInfo, Profile, ProfileStore, VideoMode};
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
    /// Ultimi controlli letti per camera: servono a tradurre i valori
    /// sulla camera collegata senza rileggere tutto a ogni movimento.
    controls_cache: HashMap<String, Vec<ControlInfo>>,
}

impl Inner {
    fn partner(&self, camera_id: &str) -> Option<String> {
        let (a, b) = self.store.settings.linked_cameras.as_ref()?;
        if a == camera_id {
            Some(b.clone())
        } else if b == camera_id {
            Some(a.clone())
        } else {
            None
        }
    }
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

/// Una camera con il nickname scelto dall'utente, se c'e.
#[derive(Serialize)]
struct CameraView {
    #[serde(flatten)]
    info: CameraInfo,
    nickname: Option<String>,
}

fn camera_views(state: &AppState, cameras: Vec<CameraInfo>) -> Vec<CameraView> {
    let inner = state.0.lock().unwrap();
    cameras
        .into_iter()
        .map(|info| CameraView { nickname: inner.store.nickname(&info.id).map(Into::into), info })
        .collect()
}

#[tauri::command]
async fn list_cameras(state: State<'_, AppState>) -> CmdResult<Vec<CameraView>> {
    let cameras = blocking(core::list_cameras).await?;
    Ok(camera_views(&state, cameras))
}

/// Da un nickname alla camera; vuoto lo toglie.
#[tauri::command]
async fn set_nickname(state: State<'_, AppState>, camera_id: String, nickname: String) -> CmdResult<()> {
    let connected = blocking(core::list_cameras).await?;
    let mut inner = state.0.lock().unwrap();
    inner.store.set_nickname(&camera_id, &nickname, &connected).map_err(err)?;
    inner.store.save().map_err(err)
}

#[tauri::command]
async fn get_controls(state: State<'_, AppState>, camera_id: String) -> CmdResult<Vec<ControlInfo>> {
    let cam = camera_id.clone();
    let controls = blocking(move || core::controls(&cam)).await?;
    state.0.lock().unwrap().controls_cache.insert(camera_id, controls.clone());
    Ok(controls)
}

#[tauri::command]
async fn get_video_modes(camera_id: String) -> CmdResult<Vec<VideoMode>> {
    blocking(move || core::video_modes(&camera_id)).await
}

/// Scrive un controllo e, se la camera e collegata a un'altra, scrive il
/// valore tradotto anche su quella. Un errore sulla camera collegata non
/// blocca la prima: viene restituito come avviso.
#[tauri::command]
async fn set_control(state: State<'_, AppState>, camera_id: String, control: ControlId, value: i64) -> CmdResult<Option<String>> {
    let cam = camera_id.clone();
    blocking(move || core::set(&cam, control, value)).await?;

    let (partner, src_info, dst_info) = {
        let inner = state.0.lock().unwrap();
        let Some(partner) = inner.partner(&camera_id) else { return Ok(None) };
        let src = inner.controls_cache.get(&camera_id).and_then(|c| c.iter().find(|i| i.id == control).cloned());
        let dst = inner.controls_cache.get(&partner).and_then(|c| c.iter().find(|i| i.id == control).cloned());
        (partner, src, dst)
    };
    let dst_info = match dst_info {
        Some(d) => Some(d),
        None => {
            let p = partner.clone();
            let controls = blocking(move || core::controls(&p)).await.ok();
            let found = controls.as_ref().and_then(|c| c.iter().find(|i| i.id == control).cloned());
            if let Some(c) = controls {
                state.0.lock().unwrap().controls_cache.insert(partner.clone(), c);
            }
            found
        }
    };
    let (Some(src), Some(dst)) = (src_info, dst_info) else { return Ok(None) };
    if dst.read_only {
        return Ok(None);
    }
    let Some(mapped) = translate::translate(&src, value, &dst) else { return Ok(None) };
    let result = blocking(move || core::set(&partner, control, mapped)).await;
    Ok(result.err().map(|e| format!("Camera collegata: {e}")))
}

/// Copia i valori di `from` su `to`, tradotti. Restituisce gli errori.
#[tauri::command]
async fn copy_from(from: String, to: String) -> CmdResult<Vec<String>> {
    blocking(move || {
        let (_, errors) = core::copy_values(&from, &to)?;
        Ok(errors.into_iter().map(|(id, e)| format!("{}: {e}", id.as_str())).collect())
    })
    .await
}

/// Collega `camera_id` a `other` (o scollega con None). Al collegamento la
/// seconda camera prende subito i valori della prima.
#[tauri::command]
async fn set_link(state: State<'_, AppState>, camera_id: String, other: Option<String>) -> CmdResult<Vec<String>> {
    {
        let mut inner = state.0.lock().unwrap();
        inner.store.settings.linked_cameras = other.clone().map(|o| (camera_id.clone(), o));
        inner.store.save().map_err(err)?;
    }
    match other {
        Some(o) => copy_from(camera_id, o).await,
        None => Ok(vec![]),
    }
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
fn set_settings(app: AppHandle, state: State<AppState>, settings: Settings) -> CmdResult<Vec<String>> {
    let (shortcuts_changed, api_changed) = {
        let mut inner = state.0.lock().unwrap();
        let old = inner.store.settings.clone();
        // Il collegamento tra camere si cambia solo con set_link.
        inner.store.settings = Settings { linked_cameras: old.linked_cameras.clone(), ..settings.clone() };
        inner.store.save().map_err(err)?;
        (
            old.shortcuts != settings.shortcuts,
            old.api_enabled != settings.api_enabled || old.api_port != settings.api_port,
        )
    };
    if let Some(tray) = app.tray_by_id("main") {
        tray.set_visible(!settings.hide_tray_icon).ok();
    }
    let mut problems = Vec::new();
    if shortcuts_changed {
        for a in automation::register_shortcuts(&app, &state, &settings.shortcuts) {
            problems.push(format!("scorciatoia non disponibile: {a}"));
        }
    }
    if api_changed {
        if let Err(e) = automation::configure_api(&app, &state) {
            problems.push(e);
        }
    }
    Ok(problems)
}

#[tauri::command]
fn all_profile_names(state: State<AppState>) -> Vec<String> {
    automation::profile_names(&state)
}

#[tauri::command]
async fn activate_profile(app: AppHandle, state: State<'_, AppState>, name: String) -> CmdResult<Vec<String>> {
    let st = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || automation::activate_by_name(&app, &st, &name).1)
        .await
        .map_err(err)
}

#[tauri::command]
fn export_profiles(state: State<AppState>, path: String) -> CmdResult<usize> {
    automation::export(&state, &path)
}

#[tauri::command]
fn import_profiles(state: State<AppState>, path: String, camera_id: Option<String>) -> CmdResult<usize> {
    automation::import(&state, &path, camera_id)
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
        let mut apps = automation::AppWatcher::new();
        loop {
            apps.tick(&app, &state);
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

/// Menu dell'icona nella barra, nella lingua dell'interfaccia.
fn tray_menu(app: &AppHandle, lang: &str) -> tauri::Result<Menu<tauri::Wry>> {
    let (open_label, quit_label) = if lang == "en" { ("Open GregCamSettings", "Quit") } else { ("Apri GregCamSettings", "Esci") };
    let open = MenuItem::with_id(app, "open", open_label, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", quit_label, true, None::<&str>)?;
    Menu::with_items(app, &[&open, &quit])
}

#[tauri::command]
fn set_language(app: AppHandle, lang: String) -> Result<(), String> {
    if let Some(tray) = app.tray_by_id("main") {
        let menu = tray_menu(&app, &lang).map_err(|e| e.to_string())?;
        tray.set_menu(Some(menu)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        w.show().ok();
        w.unminimize().ok();
        w.set_focus().ok();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
/// Fino alla 0.3 l'app si chiamava GregCam e l'avvio al login era registrato con
/// quel nome. Su Mac e Linux tolgo la voce vecchia e la ricreo col nome nuovo
/// (su Windows lo fa l'installer, vedi windows/hooks.nsh).
fn migrate_legacy_autostart(app: &tauri::AppHandle) {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use tauri_plugin_autostart::ManagerExt;
        let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) else { return };
        #[cfg(target_os = "macos")]
        let old = home.join("Library/LaunchAgents/GregCam.plist");
        #[cfg(target_os = "linux")]
        let old = std::env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".config"))
            .join("autostart/GregCam.desktop");
        if old.exists() && std::fs::remove_file(&old).is_ok() {
            if let Err(e) = app.autolaunch().enable() {
                eprintln!("GregCamSettings: avvio al login non migrato: {e}");
            }
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let _ = app;
}

pub fn run() {
    let store = ProfileStore::load().unwrap_or_default();
    let state = AppState(Arc::new(Mutex::new(Inner { store, active: HashMap::new(), controls_cache: HashMap::new() })));

    tauri::Builder::default()
        // Va registrato per primo: un secondo avvio riapre la finestra della copia gia attiva.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .manage(state.clone())
        .invoke_handler(tauri::generate_handler![
            list_cameras,
            set_nickname,
            get_controls,
            get_video_modes,
            set_control,
            copy_from,
            set_link,
            reset_defaults,
            list_profiles,
            save_profile,
            delete_profile,
            apply_profile,
            set_startup_profile,
            get_settings,
            set_settings,
            set_language,
            all_profile_names,
            activate_profile,
            export_profiles,
            import_profiles,
        ])
        .setup(move |app| {
            let menu = tray_menu(app.handle(), "it")?;
            let hide_icon = state.0.lock().unwrap().store.settings.hide_tray_icon;
            let tray = TrayIconBuilder::with_id("main")
                .icon(app.default_window_icon().cloned().expect("icona mancante"))
                .tooltip("GregCamSettings")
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
            migrate_legacy_autostart(app.handle());
            let shortcuts = state.0.lock().unwrap().store.settings.shortcuts.clone();
            automation::register_shortcuts(app.handle(), &state, &shortcuts);
            if let Err(e) = automation::configure_api(app.handle(), &state) {
                eprintln!("GregCamSettings: {e}");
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
        .expect("errore all'avvio di GregCamSettings");
}
