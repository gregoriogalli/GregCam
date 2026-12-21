//! GregCamSettings core: legge e scrive i controlli hardware delle webcam.
//!
//! - macOS: richieste UVC dirette via IOKit (`native/uvc_macos.c`)
//! - Windows: DirectShow `IAMCameraControl` e `IAMVideoProcAmp`
//! - Linux: V4L2 (`VIDIOC_QUERYCTRL`, `VIDIOC_G_CTRL`, `VIDIOC_S_CTRL`)

mod backend;
mod demo;
mod error;
pub mod model;
pub mod profile;
pub mod translate;

pub use error::{Error, Result};
pub use model::{best_mode, CameraInfo, ControlId, ControlInfo, ControlKind, MenuOption, Unit, VideoMode};
pub use profile::{Profile, ProfileStore};

/// Elenca le webcam collegate.
pub fn list_cameras() -> Result<Vec<CameraInfo>> {
    let mut cams = backend::list_cameras()?;
    if demo::enabled() {
        cams.extend(demo::list_cameras());
    }
    Ok(cams)
}

/// Elenca i controlli supportati dalla camera, con valori e limiti attuali.
pub fn controls(camera_id: &str) -> Result<Vec<ControlInfo>> {
    if demo::is_demo(camera_id) {
        return Ok(demo::controls(camera_id));
    }
    backend::controls(camera_id)
}

/// Elenca i modi video (risoluzione, fps, formato) dichiarati dalla camera.
pub fn video_modes(camera_id: &str) -> Result<Vec<VideoMode>> {
    if demo::is_demo(camera_id) {
        return Ok(demo::video_modes());
    }
    backend::video_modes(camera_id)
}

/// Copia i valori attuali di `from` su `to`, traducendoli tra range e unita
/// diverse. Restituisce i valori scritti e gli errori per controllo.
pub fn copy_values(from: &str, to: &str) -> Result<(std::collections::BTreeMap<ControlId, i64>, Vec<(ControlId, Error)>)> {
    let src = controls(from)?;
    let dst = controls(to)?;
    let values = translate::translate_all(&src, &dst);
    let errors = apply(to, &values)?;
    Ok((values, errors))
}

pub fn get(camera_id: &str, id: ControlId) -> Result<i64> {
    if demo::is_demo(camera_id) {
        return demo::get(camera_id, id);
    }
    backend::get(camera_id, id)
}

pub fn set(camera_id: &str, id: ControlId, value: i64) -> Result<()> {
    if demo::is_demo(camera_id) {
        return demo::set(camera_id, id, value);
    }
    backend::set(camera_id, id, value)
}

/// Scrive una serie di valori nell'ordine giusto: prima gli interruttori
/// automatici, poi i valori manuali. I valori manuali di un controllo il cui
/// automatico e acceso vengono saltati. Restituisce gli errori per controllo
/// senza fermarsi al primo.
pub fn apply<'a>(
    camera_id: &str,
    values: impl IntoIterator<Item = (&'a ControlId, &'a i64)>,
) -> Result<Vec<(ControlId, Error)>> {
    let available = controls(camera_id)?;
    let mut values: Vec<(ControlId, i64)> = values.into_iter().map(|(k, v)| (*k, *v)).collect();
    values.sort_by_key(|(id, _)| (!id.is_auto_switch(), *id));

    let mut errors = Vec::new();
    let mut written: std::collections::HashMap<ControlId, i64> = Default::default();
    for (id, value) in values {
        let Some(info) = available.iter().find(|c| c.id == id) else {
            continue;
        };
        if info.read_only {
            continue;
        }
        if let Some(auto) = id.governed_by() {
            if is_auto_on(auto, id, written.get(&auto).copied(), &available) {
                continue;
            }
        }
        let value = info.clamp(value);
        match set(camera_id, id, value) {
            Ok(()) => {
                written.insert(id, value);
            }
            Err(e) => errors.push((id, e)),
        }
    }
    Ok(errors)
}

/// True se l'interruttore automatico `auto` impedisce di scrivere `manual`.
fn is_auto_on(auto: ControlId, manual: ControlId, written: Option<i64>, available: &[ControlInfo]) -> bool {
    let Some(info) = available.iter().find(|c| c.id == auto) else {
        return false;
    };
    let value = written.unwrap_or(info.value);
    match auto {
        ControlId::AutoExposureMode => {
            let key = match &info.kind {
                ControlKind::Menu { options, .. } => options.iter().find(|o| o.value == value).map(|o| o.key.as_str()),
                _ => None,
            };
            match (key, manual) {
                (Some("auto"), _) => true,
                (Some("aperture_priority"), ControlId::ExposureTime) => true,
                (Some("shutter_priority"), ControlId::Iris) => true,
                _ => false,
            }
        }
        _ => value != 0,
    }
}
