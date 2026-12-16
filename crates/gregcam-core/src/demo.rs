//! Camera finta per sviluppare e provare l'interfaccia senza hardware.
//! Si attiva con la variabile d'ambiente GREGCAM_DEMO=1.

use crate::model::{CameraInfo, ControlId, ControlInfo, ControlKind, MenuOption, Unit};
use crate::{Error, Result};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub const ID: &str = "demo:webcam";

pub fn enabled() -> bool {
    std::env::var_os("GREGCAM_DEMO").is_some()
}

fn menu(keys: &[(i64, &str)], default: i64) -> ControlKind {
    ControlKind::Menu {
        options: keys.iter().map(|(v, k)| MenuOption { value: *v, key: (*k).into() }).collect(),
        default,
    }
}

fn range(min: i64, max: i64, step: i64, default: i64) -> ControlKind {
    ControlKind::Range { min, max, step, default }
}

fn spec() -> Vec<(ControlId, ControlKind, Option<Unit>)> {
    use ControlId::*;
    vec![
        (AutoExposureMode, menu(&[(1, "manual"), (8, "aperture_priority")], 8), None),
        (ExposureTime, range(3, 2047, 1, 250), Some(Unit::HundredMicroseconds)),
        (Gain, range(0, 255, 1, 0), None),
        (Brightness, range(0, 255, 1, 128), None),
        (Contrast, range(0, 255, 1, 128), None),
        (Saturation, range(0, 255, 1, 128), None),
        (Sharpness, range(0, 255, 1, 128), None),
        (WhiteBalanceAuto, ControlKind::Bool { default: true }, None),
        (WhiteBalanceTemperature, range(2000, 6500, 10, 4000), Some(Unit::Kelvin)),
        (PowerLineFrequency, menu(&[(0, "disabled"), (1, "50hz"), (2, "60hz")], 1), None),
        (BacklightCompensation, range(0, 1, 1, 0), None),
        (FocusAuto, ControlKind::Bool { default: true }, None),
        (Focus, range(0, 250, 5, 0), None),
        (Zoom, range(100, 500, 1, 100), None),
        (Pan, range(-36000, 36000, 3600, 0), None),
        (Tilt, range(-36000, 36000, 3600, 0), None),
    ]
}

fn values() -> &'static Mutex<HashMap<ControlId, i64>> {
    static V: OnceLock<Mutex<HashMap<ControlId, i64>>> = OnceLock::new();
    V.get_or_init(|| {
        Mutex::new(
            spec()
                .into_iter()
                .map(|(id, kind, unit)| {
                    let c = ControlInfo { id, kind, value: 0, unit, read_only: false };
                    (id, c.default_value())
                })
                .collect(),
        )
    })
}

pub fn list_cameras() -> Vec<CameraInfo> {
    vec![CameraInfo { id: ID.into(), name: "Webcam dimostrativa".into(), vendor_id: None, product_id: None }]
}

pub fn controls() -> Vec<ControlInfo> {
    let v = values().lock().unwrap();
    spec()
        .into_iter()
        .map(|(id, kind, unit)| ControlInfo { id, kind, value: v[&id], unit, read_only: false })
        .collect()
}

pub fn get(id: ControlId) -> Result<i64> {
    values().lock().unwrap().get(&id).copied().ok_or(Error::Unsupported(id.as_str()))
}

pub fn set(id: ControlId, value: i64) -> Result<()> {
    let mut v = values().lock().unwrap();
    match v.get_mut(&id) {
        Some(slot) => {
            *slot = value;
            Ok(())
        }
        None => Err(Error::Unsupported(id.as_str())),
    }
}
