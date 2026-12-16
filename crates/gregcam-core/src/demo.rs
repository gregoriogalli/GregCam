//! Camera finta per sviluppare e provare l'interfaccia senza hardware.
//! Si attiva con la variabile d'ambiente GREGCAM_DEMO=1.

use crate::model::{VideoMode, CameraInfo, ControlId, ControlInfo, ControlKind, MenuOption, Unit};
use crate::{Error, Result};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub const ID: &str = "demo:webcam";
pub const ID2: &str = "demo:webcam2";

pub fn is_demo(id: &str) -> bool {
    id == ID || id == ID2
}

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

/// Seconda camera finta con range in stile DirectShow, per provare la copia.
fn spec2() -> Vec<(ControlId, ControlKind, Option<Unit>)> {
    use ControlId::*;
    vec![
        (AutoExposureMode, menu(&[(0, "manual"), (1, "auto")], 1), None),
        (ExposureTime, range(-13, -1, 1, -5), Some(Unit::Log2Seconds)),
        (Gain, range(0, 100, 1, 0), None),
        (Brightness, range(-64, 64, 1, 0), None),
        (Contrast, range(0, 64, 1, 32), None),
        (Saturation, range(0, 128, 1, 64), None),
        (WhiteBalanceAuto, ControlKind::Bool { default: true }, None),
        (WhiteBalanceTemperature, range(2800, 6500, 1, 4600), Some(Unit::Kelvin)),
        (PowerLineFrequency, menu(&[(0, "disabled"), (1, "50hz"), (2, "60hz")], 1), None),
        (FocusAuto, ControlKind::Bool { default: true }, None),
        (Focus, range(1, 1022, 1, 68), None),
    ]
}

fn spec_for(cam: &str) -> Vec<(ControlId, ControlKind, Option<Unit>)> {
    if cam == ID2 { spec2() } else { spec() }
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

fn values() -> &'static Mutex<HashMap<(String, ControlId), i64>> {
    static V: OnceLock<Mutex<HashMap<(String, ControlId), i64>>> = OnceLock::new();
    V.get_or_init(|| {
        let mut m = HashMap::new();
        for cam in [ID, ID2] {
            for (id, kind, unit) in spec_for(cam) {
                let c = ControlInfo { id, kind, value: 0, unit, read_only: false };
                m.insert((cam.to_string(), id), c.default_value());
            }
        }
        Mutex::new(m)
    })
}

pub fn list_cameras() -> Vec<CameraInfo> {
    let mut cams = vec![CameraInfo { id: ID.into(), name: "Webcam dimostrativa".into(), vendor_id: None, product_id: None }];
    if std::env::var("GREGCAM_DEMO").as_deref() == Ok("2") {
        cams.push(CameraInfo { id: ID2.into(), name: "Seconda webcam dimostrativa".into(), vendor_id: None, product_id: None });
    }
    cams
}

pub fn controls(cam: &str) -> Vec<ControlInfo> {
    let v = values().lock().unwrap();
    spec_for(cam)
        .into_iter()
        .map(|(id, kind, unit)| ControlInfo { id, kind, value: v[&(cam.to_string(), id)], unit, read_only: false })
        .collect()
}

pub fn get(cam: &str, id: ControlId) -> Result<i64> {
    values().lock().unwrap().get(&(cam.to_string(), id)).copied().ok_or(Error::Unsupported(id.as_str()))
}

pub fn set(cam: &str, id: ControlId, value: i64) -> Result<()> {
    let mut v = values().lock().unwrap();
    match v.get_mut(&(cam.to_string(), id)) {
        Some(slot) => {
            *slot = value;
            Ok(())
        }
        None => Err(Error::Unsupported(id.as_str())),
    }
}

pub fn video_modes() -> Vec<VideoMode> {
    [(640, 480, 30.0), (1280, 720, 30.0), (1920, 1080, 30.0)]
        .into_iter()
        .map(|(width, height, fps)| VideoMode { width, height, fps: Some(fps), format: "MJPEG".into() })
        .collect()
}
