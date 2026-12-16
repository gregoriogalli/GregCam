//! GregCam core: legge e scrive i controlli hardware delle webcam.
//!
//! - macOS: richieste UVC dirette via IOKit (`native/uvc_macos.c`)
//! - Windows: DirectShow `IAMCameraControl` e `IAMVideoProcAmp`
//! - Linux: V4L2 (`VIDIOC_QUERYCTRL`, `VIDIOC_G_CTRL`, `VIDIOC_S_CTRL`)

mod backend;
mod demo;
mod error;
pub mod model;
pub mod profile;

pub use error::{Error, Result};
pub use model::{CameraInfo, ControlId, ControlInfo, ControlKind, MenuOption, Unit};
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
    if camera_id == demo::ID {
        return Ok(demo::controls());
    }
    backend::controls(camera_id)
}

pub fn get(camera_id: &str, id: ControlId) -> Result<i64> {
    if camera_id == demo::ID {
        return demo::get(id);
    }
    backend::get(camera_id, id)
}

pub fn set(camera_id: &str, id: ControlId, value: i64) -> Result<()> {
    if camera_id == demo::ID {
        return demo::set(id, value);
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
            if is_auto_on(auto, written.get(&auto).copied(), &available) {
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

/// True se l'interruttore automatico `auto` risulta acceso.
fn is_auto_on(auto: ControlId, written: Option<i64>, available: &[ControlInfo]) -> bool {
    let Some(info) = available.iter().find(|c| c.id == auto) else {
        return false;
    };
    let value = written.unwrap_or(info.value);
    match auto {
        ControlId::AutoExposureMode => match &info.kind {
            ControlKind::Menu { options, .. } => options
                .iter()
                .find(|o| o.value == value)
                .map(|o| o.key == "auto")
                .unwrap_or(false),
            _ => false,
        },
        _ => value != 0,
    }
}
