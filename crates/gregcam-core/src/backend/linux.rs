//! Backend Linux: V4L2.
//!
//! Le strutture sono dichiarate qui a mano (stessi layout di
//! `linux/videodev2.h`) per non dipendere da bindgen o libclang.

use crate::model::{CameraInfo, ControlId, ControlInfo, ControlKind, MenuOption, Unit};
use crate::{Error, Result};
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const V4L2_CAP_VIDEO_CAPTURE: u32 = 0x0000_0001;
const V4L2_CAP_DEVICE_CAPS: u32 = 0x8000_0000;

const V4L2_CTRL_TYPE_INTEGER: u32 = 1;
const V4L2_CTRL_TYPE_BOOLEAN: u32 = 2;
const V4L2_CTRL_TYPE_MENU: u32 = 3;

const V4L2_CTRL_FLAG_DISABLED: u32 = 0x0001;
const V4L2_CTRL_FLAG_READ_ONLY: u32 = 0x0004;

const CID_BASE: u32 = 0x0098_0900;
const CID_CAMERA_BASE: u32 = 0x009a_0900;

#[repr(C)]
#[derive(Default)]
struct V4l2Capability {
    driver: [u8; 16],
    card: [u8; 32],
    bus_info: [u8; 32],
    version: u32,
    capabilities: u32,
    device_caps: u32,
    reserved: [u32; 3],
}

#[repr(C)]
#[derive(Default)]
struct V4l2Queryctrl {
    id: u32,
    type_: u32,
    name: [u8; 32],
    minimum: i32,
    maximum: i32,
    step: i32,
    default_value: i32,
    flags: u32,
    reserved: [u32; 2],
}

#[repr(C)]
#[derive(Default)]
struct V4l2Control {
    id: u32,
    value: i32,
}

#[repr(C, packed)]
struct V4l2Querymenu {
    id: u32,
    index: u32,
    name: [u8; 32],
    reserved: u32,
}

const _: () = assert!(std::mem::size_of::<V4l2Capability>() == 104);
const _: () = assert!(std::mem::size_of::<V4l2Queryctrl>() == 68);
const _: () = assert!(std::mem::size_of::<V4l2Control>() == 8);
const _: () = assert!(std::mem::size_of::<V4l2Querymenu>() == 44);

nix::ioctl_read!(vidioc_querycap, b'V', 0, V4l2Capability);
nix::ioctl_readwrite!(vidioc_g_ctrl, b'V', 27, V4l2Control);
nix::ioctl_readwrite!(vidioc_s_ctrl, b'V', 28, V4l2Control);
nix::ioctl_readwrite!(vidioc_queryctrl, b'V', 36, V4l2Queryctrl);
nix::ioctl_readwrite!(vidioc_querymenu, b'V', 37, V4l2Querymenu);

fn cid(id: ControlId) -> u32 {
    match id {
        ControlId::Brightness => CID_BASE,
        ControlId::Contrast => CID_BASE + 1,
        ControlId::Saturation => CID_BASE + 2,
        ControlId::Hue => CID_BASE + 3,
        ControlId::WhiteBalanceAuto => CID_BASE + 12,
        ControlId::Gamma => CID_BASE + 16,
        ControlId::Gain => CID_BASE + 19,
        ControlId::PowerLineFrequency => CID_BASE + 24,
        ControlId::WhiteBalanceTemperature => CID_BASE + 26,
        ControlId::Sharpness => CID_BASE + 27,
        ControlId::BacklightCompensation => CID_BASE + 28,
        ControlId::AutoExposureMode => CID_CAMERA_BASE + 1,
        ControlId::ExposureTime => CID_CAMERA_BASE + 2,
        ControlId::Pan => CID_CAMERA_BASE + 8,
        ControlId::Tilt => CID_CAMERA_BASE + 9,
        ControlId::Focus => CID_CAMERA_BASE + 10,
        ControlId::FocusAuto => CID_CAMERA_BASE + 12,
        ControlId::Zoom => CID_CAMERA_BASE + 13,
        ControlId::Iris => CID_CAMERA_BASE + 17,
    }
}

fn unit(id: ControlId) -> Option<Unit> {
    match id {
        ControlId::ExposureTime => Some(Unit::HundredMicroseconds),
        ControlId::WhiteBalanceTemperature => Some(Unit::Kelvin),
        _ => None,
    }
}

/// Chiavi normalizzate per le voci dei menu V4L2.
fn menu_key(id: ControlId, index: u32) -> String {
    match (id, index) {
        // V4L2_EXPOSURE_AUTO, _MANUAL, _SHUTTER_PRIORITY, _APERTURE_PRIORITY
        (ControlId::AutoExposureMode, 0) => "auto".into(),
        (ControlId::AutoExposureMode, 1) => "manual".into(),
        (ControlId::AutoExposureMode, 2) => "shutter_priority".into(),
        (ControlId::AutoExposureMode, 3) => "aperture_priority".into(),
        (ControlId::PowerLineFrequency, 0) => "disabled".into(),
        (ControlId::PowerLineFrequency, 1) => "50hz".into(),
        (ControlId::PowerLineFrequency, 2) => "60hz".into(),
        (ControlId::PowerLineFrequency, 3) => "auto".into(),
        (_, i) => format!("option_{i}"),
    }
}

fn os_err(path: &Path, e: nix::Error) -> Error {
    match e {
        nix::Error::EACCES | nix::Error::EPERM => Error::PermissionDenied(format!(
            "{}: aggiungi l'utente al gruppo video",
            path.display()
        )),
        other => Error::Os(format!("{}: {other}", path.display())),
    }
}

fn open(path: &Path) -> Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::PermissionDenied => Error::PermissionDenied(format!(
                "{}: aggiungi l'utente al gruppo video",
                path.display()
            )),
            std::io::ErrorKind::NotFound => Error::CameraNotFound(path.display().to_string()),
            _ => Error::Io(e),
        })
}

fn cstr(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

/// Dati USB della camera letti da sysfs; vuoti se non e USB.
#[derive(Default, Clone)]
struct UsbInfo {
    vendor_id: Option<u16>,
    product_id: Option<u16>,
    serial: Option<String>,
    /// Cartella sysfs del dispositivo: diversa per ogni camera fisica.
    port: Option<PathBuf>,
}

impl UsbInfo {
    /// Altra camera fisica, stesso modello e stesso seriale (o nessuno):
    /// per udev sono indistinguibili e si contendono lo stesso link by-id.
    fn is_twin_of(&self, other: &UsbInfo) -> bool {
        self.vendor_id.is_some()
            && self.vendor_id == other.vendor_id
            && self.product_id == other.product_id
            && self.serial == other.serial
            && self.port != other.port
    }
}

fn usb_info(dev: &Path) -> UsbInfo {
    let Some(name) = dev.file_name() else { return UsbInfo::default() };
    let base = PathBuf::from("/sys/class/video4linux").join(name).join("device/..");
    let read = |f: &str| {
        std::fs::read_to_string(base.join(f))
            .ok()
            .and_then(|s| u16::from_str_radix(s.trim(), 16).ok())
    };
    UsbInfo {
        vendor_id: read("idVendor"),
        product_id: read("idProduct"),
        serial: std::fs::read_to_string(base.join("serial")).ok().map(|s| s.trim().to_string()),
        port: std::fs::canonicalize(&base).ok(),
    }
}

/// Il link a `dev` dentro `dir`; se sono piu d'uno, il primo in ordine alfabetico.
fn link_to(dir: &str, dev: &Path) -> Option<String> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| std::fs::canonicalize(p).is_ok_and(|target| target == dev))
        .min()
        .map(|p| p.display().to_string())
}

/// Identificativo stabile: il link by-id (segue la camera su ogni porta) o, se
/// c'e una gemella collegata, quello by-path (legato alla porta USB).
fn stable_id(dev: &Path, has_twin: bool) -> String {
    let by_id = if has_twin { None } else { link_to("/dev/v4l/by-id", dev) };
    by_id
        .or_else(|| link_to("/dev/v4l/by-path", dev))
        .unwrap_or_else(|| dev.display().to_string())
}

fn resolve(camera_id: &str) -> Result<PathBuf> {
    std::fs::canonicalize(camera_id).map_err(|_| Error::CameraNotFound(camera_id.into()))
}

pub fn list_cameras() -> Result<Vec<CameraInfo>> {
    let mut nodes: Vec<PathBuf> = std::fs::read_dir("/dev")?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("video"))
        })
        .collect();
    nodes.sort_by_key(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.trim_start_matches("video").parse::<u32>().ok())
            .unwrap_or(u32::MAX)
    });

    let mut found: Vec<(PathBuf, String, UsbInfo)> = Vec::new();
    for path in nodes {
        let Ok(file) = open(&path) else { continue };
        let mut cap = V4l2Capability::default();
        if unsafe { vidioc_querycap(file.as_raw_fd(), &mut cap) }.is_err() {
            continue;
        }
        let caps = if cap.capabilities & V4L2_CAP_DEVICE_CAPS != 0 {
            cap.device_caps
        } else {
            cap.capabilities
        };
        // Salta i nodi di metadati che uvcvideo crea accanto a ogni camera.
        if caps & V4L2_CAP_VIDEO_CAPTURE == 0 {
            continue;
        }
        let usb = usb_info(&path);
        found.push((path, cstr(&cap.card), usb));
    }
    Ok(found
        .iter()
        .map(|(path, name, usb)| CameraInfo {
            id: stable_id(path, found.iter().any(|(_, _, other)| usb.is_twin_of(other))),
            name: name.clone(),
            vendor_id: usb.vendor_id,
            product_id: usb.product_id,
        })
        .collect())
}

fn query(file: &File, id: ControlId) -> Option<V4l2Queryctrl> {
    let mut q = V4l2Queryctrl { id: cid(id), ..Default::default() };
    unsafe { vidioc_queryctrl(file.as_raw_fd(), &mut q) }.ok()?;
    if q.flags & V4L2_CTRL_FLAG_DISABLED != 0 {
        return None;
    }
    Some(q)
}

fn menu_options(file: &File, id: ControlId, q: &V4l2Queryctrl) -> Vec<MenuOption> {
    let mut options = Vec::new();
    for index in q.minimum.max(0) as u32..=q.maximum.max(0) as u32 {
        let mut m = V4l2Querymenu { id: q.id, index, name: [0; 32], reserved: 0 };
        if unsafe { vidioc_querymenu(file.as_raw_fd(), &mut m) }.is_ok() {
            options.push(MenuOption { value: index as i64, key: menu_key(id, index) });
        }
    }
    options
}

fn read_value(file: &File, path: &Path, id: ControlId) -> Result<i64> {
    let mut c = V4l2Control { id: cid(id), value: 0 };
    unsafe { vidioc_g_ctrl(file.as_raw_fd(), &mut c) }.map_err(|e| os_err(path, e))?;
    Ok(c.value as i64)
}

pub fn controls(camera_id: &str) -> Result<Vec<ControlInfo>> {
    let path = resolve(camera_id)?;
    let file = open(&path)?;
    let mut out = Vec::new();
    for id in ControlId::ALL {
        let Some(q) = query(&file, id) else { continue };
        let kind = match q.type_ {
            V4L2_CTRL_TYPE_INTEGER => ControlKind::Range {
                min: q.minimum as i64,
                max: q.maximum as i64,
                step: q.step.max(1) as i64,
                default: q.default_value as i64,
            },
            V4L2_CTRL_TYPE_BOOLEAN => ControlKind::Bool { default: q.default_value != 0 },
            V4L2_CTRL_TYPE_MENU => ControlKind::Menu {
                options: menu_options(&file, id, &q),
                default: q.default_value as i64,
            },
            _ => continue,
        };
        // Alcuni controlli "inattivi" (es. esposizione con auto acceso)
        // non si leggono: in quel caso mostriamo il default.
        let value = read_value(&file, &path, id).unwrap_or(q.default_value as i64);
        out.push(ControlInfo {
            id,
            kind,
            value,
            unit: unit(id),
            read_only: q.flags & V4L2_CTRL_FLAG_READ_ONLY != 0,
        });
    }
    Ok(out)
}

pub fn get(camera_id: &str, id: ControlId) -> Result<i64> {
    let path = resolve(camera_id)?;
    let file = open(&path)?;
    if query(&file, id).is_none() {
        return Err(Error::Unsupported(id.as_str()));
    }
    read_value(&file, &path, id)
}

pub fn set(camera_id: &str, id: ControlId, value: i64) -> Result<()> {
    let path = resolve(camera_id)?;
    let file = open(&path)?;
    if query(&file, id).is_none() {
        return Err(Error::Unsupported(id.as_str()));
    }
    let mut c = V4l2Control { id: cid(id), value: value as i32 };
    unsafe { vidioc_s_ctrl(file.as_raw_fd(), &mut c) }.map_err(|e| os_err(&path, e))?;
    Ok(())
}

#[repr(C)]
#[derive(Default)]
struct V4l2Fmtdesc {
    index: u32,
    type_: u32,
    flags: u32,
    description: [u8; 32],
    pixelformat: u32,
    mbus_code: u32,
    reserved: [u32; 3],
}

#[repr(C)]
#[derive(Default)]
struct V4l2Frmsizeenum {
    index: u32,
    pixel_format: u32,
    type_: u32,
    // unione: discrete {width, height} oppure stepwise {min_w, max_w, step_w, min_h, max_h, step_h}
    data: [u32; 6],
    reserved: [u32; 2],
}

#[repr(C)]
#[derive(Default)]
struct V4l2Frmivalenum {
    index: u32,
    pixel_format: u32,
    width: u32,
    height: u32,
    type_: u32,
    // unione: discrete {num, den} oppure stepwise {min, max, step} come frazioni
    data: [u32; 6],
    reserved: [u32; 2],
}

const _: () = assert!(std::mem::size_of::<V4l2Fmtdesc>() == 64);
const _: () = assert!(std::mem::size_of::<V4l2Frmsizeenum>() == 44);
const _: () = assert!(std::mem::size_of::<V4l2Frmivalenum>() == 52);

nix::ioctl_readwrite!(vidioc_enum_fmt, b'V', 2, V4l2Fmtdesc);
nix::ioctl_readwrite!(vidioc_enum_framesizes, b'V', 74, V4l2Frmsizeenum);
nix::ioctl_readwrite!(vidioc_enum_frameintervals, b'V', 75, V4l2Frmivalenum);

const V4L2_BUF_TYPE_VIDEO_CAPTURE: u32 = 1;
const V4L2_FRMSIZE_TYPE_DISCRETE: u32 = 1;
const V4L2_FRMIVAL_TYPE_DISCRETE: u32 = 1;

fn fourcc(code: u32) -> String {
    let b = code.to_le_bytes();
    String::from_utf8_lossy(&b).trim().to_string()
}

fn max_fps(file: &File, pixel_format: u32, width: u32, height: u32) -> Option<f32> {
    let mut best: Option<f32> = None;
    for index in 0..64 {
        let mut iv = V4l2Frmivalenum { index, pixel_format, width, height, ..Default::default() };
        if unsafe { vidioc_enum_frameintervals(file.as_raw_fd(), &mut iv) }.is_err() {
            break;
        }
        // Intervallo minimo = fps massimi. Per stepwise il minimo e nei primi due campi.
        let (num, den) = (iv.data[0], iv.data[1]);
        if num > 0 {
            let fps = den as f32 / num as f32;
            best = Some(best.map_or(fps, |b: f32| b.max(fps)));
        }
        if iv.type_ != V4L2_FRMIVAL_TYPE_DISCRETE {
            break;
        }
    }
    best
}

pub fn video_modes(camera_id: &str) -> Result<Vec<crate::VideoMode>> {
    let path = resolve(camera_id)?;
    let file = open(&path)?;
    let mut modes = Vec::new();
    for fmt_index in 0..32 {
        let mut f = V4l2Fmtdesc { index: fmt_index, type_: V4L2_BUF_TYPE_VIDEO_CAPTURE, ..Default::default() };
        if unsafe { vidioc_enum_fmt(file.as_raw_fd(), &mut f) }.is_err() {
            break;
        }
        for size_index in 0..64 {
            let mut s = V4l2Frmsizeenum { index: size_index, pixel_format: f.pixelformat, ..Default::default() };
            if unsafe { vidioc_enum_framesizes(file.as_raw_fd(), &mut s) }.is_err() {
                break;
            }
            let (w, h) = if s.type_ == V4L2_FRMSIZE_TYPE_DISCRETE {
                (s.data[0], s.data[1])
            } else {
                (s.data[1], s.data[4]) // stepwise/continuous: massimi
            };
            modes.push(crate::VideoMode {
                width: w,
                height: h,
                fps: max_fps(&file, f.pixelformat, w, h),
                format: fourcc(f.pixelformat),
            });
            if s.type_ != V4L2_FRMSIZE_TYPE_DISCRETE {
                break;
            }
        }
    }
    Ok(modes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usb(product: u16, serial: Option<&str>, port: &str) -> UsbInfo {
        UsbInfo { vendor_id: Some(0x1b3f), product_id: Some(product), serial: serial.map(Into::into), port: Some(port.into()) }
    }

    #[test]
    fn twins_are_same_model_and_serial_on_another_port() {
        let cam = usb(1, None, "1-1");
        assert!(cam.is_twin_of(&usb(1, None, "1-2")));
        assert!(!cam.is_twin_of(&usb(1, None, "1-1"))); // secondo nodo video della stessa camera
        assert!(!cam.is_twin_of(&usb(2, None, "1-2")));
        assert!(!usb(1, Some("A"), "1-1").is_twin_of(&usb(1, Some("B"), "1-2")));
        assert!(!UsbInfo::default().is_twin_of(&UsbInfo::default()));
    }
}
