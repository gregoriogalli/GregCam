//! Backend macOS: richieste UVC dirette via IOKit (vedi `native/uvc_macos.c`).
//!
//! Funziona con le webcam USB UVC. Le camere interne dei Mac (FaceTime HD,
//! camere Apple Silicon) e lo Studio Display non sono UVC e non compaiono.

use crate::model::{CameraInfo, ControlId, ControlInfo, ControlKind, MenuOption, Unit};
use crate::{Error, Result};
use std::ffi::{c_char, c_int, c_void, CStr};

#[repr(C)]
#[derive(Clone, Copy)]
struct GcCamera {
    location: u32,
    vendor_id: u16,
    product_id: u16,
    interface_number: u8,
    camera_terminal_id: u8,
    processing_unit_id: u8,
    _pad: u8,
    name: [c_char; 128],
    serial: [c_char; 64],
}

extern "C" {
    fn gc_list(out: *mut GcCamera, max: c_int) -> c_int;
    fn gc_request(location: u32, request: u8, unit: u8, selector: u8, data: *mut c_void, length: u16) -> c_int;
}

const GC_ERR_NOT_FOUND: c_int = -1;
const GC_ERR_UNSUPPORTED: c_int = -2;
const GC_ERR_PERMISSION: c_int = -3;

const SET_CUR: u8 = 0x01;
const GET_CUR: u8 = 0x81;
const GET_MIN: u8 = 0x82;
const GET_MAX: u8 = 0x83;
const GET_RES: u8 = 0x84;
const GET_INFO: u8 = 0x86;
const GET_DEF: u8 = 0x87;

const UNIT_CAMERA: u8 = 0;
const UNIT_PROCESSING: u8 = 1;

/// Bit di GET_INFO: supporta SET.
const INFO_SET: u8 = 0x02;

/// Descrizione UVC di un controllo: unita, selettore, lunghezza in byte,
/// con segno, offset dentro il dato (per pan e tilt che condividono 8 byte).
#[derive(Clone, Copy)]
struct Uvc {
    unit: u8,
    selector: u8,
    len: u16,
    signed: bool,
    offset: usize,
    width: usize,
}

const fn ctl(unit: u8, selector: u8, len: u16, signed: bool) -> Uvc {
    Uvc { unit, selector, len, signed, offset: 0, width: len as usize }
}

fn uvc(id: ControlId) -> Uvc {
    match id {
        ControlId::AutoExposureMode => ctl(UNIT_CAMERA, 0x02, 1, false),
        ControlId::ExposureTime => ctl(UNIT_CAMERA, 0x04, 4, false),
        ControlId::Focus => ctl(UNIT_CAMERA, 0x06, 2, false),
        ControlId::FocusAuto => ctl(UNIT_CAMERA, 0x08, 1, false),
        ControlId::Iris => ctl(UNIT_CAMERA, 0x09, 2, false),
        ControlId::Zoom => ctl(UNIT_CAMERA, 0x0B, 2, false),
        ControlId::Pan => Uvc { offset: 0, width: 4, ..ctl(UNIT_CAMERA, 0x0D, 8, true) },
        ControlId::Tilt => Uvc { offset: 4, width: 4, ..ctl(UNIT_CAMERA, 0x0D, 8, true) },
        ControlId::BacklightCompensation => ctl(UNIT_PROCESSING, 0x01, 2, false),
        ControlId::Brightness => ctl(UNIT_PROCESSING, 0x02, 2, true),
        ControlId::Contrast => ctl(UNIT_PROCESSING, 0x03, 2, false),
        ControlId::Gain => ctl(UNIT_PROCESSING, 0x04, 2, false),
        ControlId::PowerLineFrequency => ctl(UNIT_PROCESSING, 0x05, 1, false),
        ControlId::Hue => ctl(UNIT_PROCESSING, 0x06, 2, true),
        ControlId::Saturation => ctl(UNIT_PROCESSING, 0x07, 2, false),
        ControlId::Sharpness => ctl(UNIT_PROCESSING, 0x08, 2, false),
        ControlId::Gamma => ctl(UNIT_PROCESSING, 0x09, 2, false),
        ControlId::WhiteBalanceTemperature => ctl(UNIT_PROCESSING, 0x0A, 2, false),
        ControlId::WhiteBalanceAuto => ctl(UNIT_PROCESSING, 0x0B, 1, false),
    }
}

fn unit(id: ControlId) -> Option<Unit> {
    match id {
        ControlId::ExposureTime => Some(Unit::HundredMicroseconds),
        ControlId::WhiteBalanceTemperature => Some(Unit::Kelvin),
        _ => None,
    }
}

fn cstring(buf: &[c_char]) -> String {
    unsafe { CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().trim().to_string()
}

fn raw_cameras() -> Result<Vec<GcCamera>> {
    let mut buf: Vec<GcCamera> = vec![unsafe { std::mem::zeroed() }; 32];
    let n = unsafe { gc_list(buf.as_mut_ptr(), buf.len() as c_int) };
    if n < 0 {
        return Err(Error::Os("IOKit: enumerazione USB non riuscita".into()));
    }
    buf.truncate(n as usize);
    Ok(buf)
}

fn camera_id(c: &GcCamera) -> String {
    let serial = cstring(&c.serial);
    let tail = if serial.is_empty() { format!("loc{:08x}", c.location) } else { serial };
    format!("usb:{:04x}:{:04x}:{tail}", c.vendor_id, c.product_id)
}

/// Gli id delle camere, nello stesso ordine. Alcuni modelli hanno lo stesso
/// seriale su ogni esemplare: in quel caso si aggiunge la porta USB.
fn camera_ids(cams: &[GcCamera]) -> Vec<String> {
    let ids: Vec<String> = cams.iter().map(camera_id).collect();
    ids.iter()
        .zip(cams)
        .map(|(id, c)| {
            if ids.iter().filter(|other| *other == id).count() > 1 {
                format!("{id}:loc{:08x}", c.location)
            } else {
                id.clone()
            }
        })
        .collect()
}

fn location(camera_id: &str) -> Result<u32> {
    let cams = raw_cameras()?;
    camera_ids(&cams)
        .iter()
        .position(|id| id == camera_id)
        .map(|i| cams[i].location)
        .ok_or_else(|| Error::CameraNotFound(camera_id.into()))
}

fn request(loc: u32, req: u8, u: Uvc, data: &mut [u8]) -> Result<()> {
    let r = unsafe {
        gc_request(loc, req, u.unit, u.selector, data.as_mut_ptr() as *mut c_void, data.len() as u16)
    };
    match r {
        0 => Ok(()),
        GC_ERR_NOT_FOUND => Err(Error::CameraNotFound(format!("location {loc:08x}"))),
        GC_ERR_UNSUPPORTED => Err(Error::Unsupported("selettore UVC")),
        GC_ERR_PERMISSION => Err(Error::PermissionDenied("accesso USB negato".into())),
        other => Err(Error::Os(format!("richiesta UVC fallita ({other})"))),
    }
}

fn decode(u: Uvc, data: &[u8]) -> i64 {
    let bytes = &data[u.offset..u.offset + u.width];
    let mut v: u64 = 0;
    for (i, b) in bytes.iter().enumerate() {
        v |= (*b as u64) << (8 * i);
    }
    if u.signed && u.width < 8 {
        let shift = 64 - 8 * u.width as u32;
        ((v << shift) as i64) >> shift
    } else {
        v as i64
    }
}

fn encode(u: Uvc, data: &mut [u8], value: i64) {
    for i in 0..u.width {
        data[u.offset + i] = ((value >> (8 * i)) & 0xff) as u8;
    }
}

fn read(loc: u32, req: u8, u: Uvc) -> Result<i64> {
    let mut data = vec![0u8; u.len as usize];
    request(loc, req, u, &mut data)?;
    Ok(decode(u, &data))
}

/// Il modo esposizione UVC e una maschera: 1 manuale, 2 auto, 4 priorita tempo, 8 priorita diaframma.
fn ae_options(bitmap: i64) -> Vec<MenuOption> {
    [(1, "manual"), (2, "auto"), (4, "shutter_priority"), (8, "aperture_priority")]
        .into_iter()
        .filter(|(bit, _)| bitmap & bit != 0)
        .map(|(bit, key)| MenuOption { value: bit, key: key.into() })
        .collect()
}

fn info_for(loc: u32, id: ControlId) -> Option<ControlInfo> {
    let u = uvc(id);
    let mut info = [0u8; 1];
    request(loc, GET_INFO, u, &mut info).ok()?;
    let value = read(loc, GET_CUR, u).ok()?;
    let default = read(loc, GET_DEF, u).unwrap_or(value);
    let kind = match id {
        ControlId::AutoExposureMode => {
            let res = read(loc, GET_RES, u).unwrap_or(value | default);
            ControlKind::Menu { options: ae_options(res), default }
        }
        ControlId::WhiteBalanceAuto | ControlId::FocusAuto => ControlKind::Bool { default: default != 0 },
        ControlId::PowerLineFrequency => {
            let max = read(loc, GET_MAX, u).unwrap_or(2);
            let min = read(loc, GET_MIN, u).unwrap_or(0);
            let keys = ["disabled", "50hz", "60hz", "auto"];
            let options = (min..=max)
                .filter_map(|v| keys.get(v as usize).map(|k| MenuOption { value: v, key: (*k).into() }))
                .collect();
            ControlKind::Menu { options, default }
        }
        _ => ControlKind::Range {
            min: read(loc, GET_MIN, u).ok()?,
            max: read(loc, GET_MAX, u).ok()?,
            step: read(loc, GET_RES, u).unwrap_or(1).max(1),
            default,
        },
    };
    Some(ControlInfo { id, kind, value, unit: unit(id), read_only: info[0] & INFO_SET == 0 })
}

pub fn list_cameras() -> Result<Vec<CameraInfo>> {
    let cams = raw_cameras()?;
    Ok(camera_ids(&cams)
        .into_iter()
        .zip(&cams)
        .map(|(id, c)| CameraInfo {
            id,
            name: {
                let n = cstring(&c.name);
                if n.is_empty() { "Webcam USB".into() } else { n }
            },
            vendor_id: Some(c.vendor_id),
            product_id: Some(c.product_id),
        })
        .collect())
}

pub fn controls(camera_id: &str) -> Result<Vec<ControlInfo>> {
    let loc = location(camera_id)?;
    Ok(ControlId::ALL.into_iter().filter_map(|id| info_for(loc, id)).collect())
}

pub fn get(camera_id: &str, id: ControlId) -> Result<i64> {
    read(location(camera_id)?, GET_CUR, uvc(id))
}

pub fn set(camera_id: &str, id: ControlId, value: i64) -> Result<()> {
    let loc = location(camera_id)?;
    let u = uvc(id);
    let mut data = vec![0u8; u.len as usize];
    if u.width < u.len as usize {
        // Pan e tilt viaggiano insieme: rileggo l'altro valore per non cambiarlo.
        request(loc, GET_CUR, u, &mut data)?;
    }
    encode(u, &mut data, value);
    request(loc, SET_CUR, u, &mut data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_round_trip() {
        let u = uvc(ControlId::Brightness);
        let mut d = [0u8; 2];
        encode(u, &mut d, -64);
        assert_eq!(decode(u, &d), -64);
    }

    #[test]
    fn pan_tilt_share_buffer() {
        let mut d = [0u8; 8];
        encode(uvc(ControlId::Pan), &mut d, -3600);
        encode(uvc(ControlId::Tilt), &mut d, 7200);
        assert_eq!(decode(uvc(ControlId::Pan), &d), -3600);
        assert_eq!(decode(uvc(ControlId::Tilt), &d), 7200);
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct GcMode {
    width: u16,
    height: u16,
    min_interval: u32,
    format: [c_char; 8],
}

extern "C" {
    fn gc_modes(location: u32, out: *mut GcMode, max: c_int) -> c_int;
}

pub fn video_modes(camera_id: &str) -> Result<Vec<crate::VideoMode>> {
    let loc = location(camera_id)?;
    let mut buf: Vec<GcMode> = vec![unsafe { std::mem::zeroed() }; 256];
    let n = unsafe { gc_modes(loc, buf.as_mut_ptr(), buf.len() as c_int) };
    if n < 0 {
        return Err(Error::CameraNotFound(camera_id.into()));
    }
    buf.truncate(n as usize);
    Ok(buf
        .iter()
        .map(|m| crate::VideoMode {
            width: m.width as u32,
            height: m.height as u32,
            fps: (m.min_interval > 0).then(|| 10_000_000f32 / m.min_interval as f32),
            format: cstring(&m.format),
        })
        .collect())
}
