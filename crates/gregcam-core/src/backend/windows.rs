//! Backend Windows: DirectShow `IAMCameraControl` e `IAMVideoProcAmp`.
//!
//! Funziona con tutte le webcam UVC (USB e la maggior parte delle interne).
//! Su Windows "auto" non e un controllo a parte ma un flag della proprieta:
//! `AutoExposureMode`, `WhiteBalanceAuto` e `FocusAuto` sono quindi controlli
//! sintetici che leggono e scrivono il flag di Exposure, WhiteBalance e Focus.

use crate::model::{CameraInfo, ControlId, ControlInfo, ControlKind, MenuOption, Unit};
use crate::{Error, Result};
use windows::core::{Interface, BSTR, PCWSTR};
use windows::core::GUID;
use windows::Win32::Media::DirectShow::{IAMCameraControl, IAMVideoProcAmp, IBaseFilter, ICreateDevEnum};
use windows::Win32::System::Com::StructuredStorage::IPropertyBag;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IEnumMoniker, IMoniker, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Variant::VARIANT;

const CLSID_SYSTEM_DEVICE_ENUM: GUID = GUID::from_u128(0x62be5d10_60eb_11d0_bd3b_00a0c911ce86);
const CLSID_VIDEO_INPUT_DEVICE_CATEGORY: GUID = GUID::from_u128(0x860bb310_5d01_11d0_bd3b_00a0c911ce86);

const FLAG_AUTO: i32 = 1;
const FLAG_MANUAL: i32 = 2;

// CameraControlProperty
const CC_PAN: i32 = 0;
const CC_TILT: i32 = 1;
const CC_ZOOM: i32 = 3;
const CC_EXPOSURE: i32 = 4;
const CC_IRIS: i32 = 5;
const CC_FOCUS: i32 = 6;

// VideoProcAmpProperty
const VP_BRIGHTNESS: i32 = 0;
const VP_CONTRAST: i32 = 1;
const VP_HUE: i32 = 2;
const VP_SATURATION: i32 = 3;
const VP_SHARPNESS: i32 = 4;
const VP_GAMMA: i32 = 5;
const VP_WHITE_BALANCE: i32 = 7;
const VP_BACKLIGHT: i32 = 8;
const VP_GAIN: i32 = 9;
/// KSPROPERTY_VIDEOPROCAMP_POWERLINE_FREQUENCY: non e nell'enum DirectShow
/// ma i driver UVC di Windows la espongono con questo indice.
const VP_POWERLINE: i32 = 13;

#[derive(Clone, Copy)]
enum Target {
    Camera(i32),
    ProcAmp(i32),
}

/// Come un ControlId si traduce in DirectShow.
#[derive(Clone, Copy)]
enum Mapping {
    /// Valore della proprieta.
    Value(Target),
    /// Flag auto/manuale della proprieta.
    AutoFlag(Target),
}

fn mapping(id: ControlId) -> Mapping {
    use Mapping::*;
    use Target::*;
    match id {
        ControlId::AutoExposureMode => AutoFlag(Camera(CC_EXPOSURE)),
        ControlId::ExposureTime => Value(Camera(CC_EXPOSURE)),
        ControlId::Iris => Value(Camera(CC_IRIS)),
        ControlId::FocusAuto => AutoFlag(Camera(CC_FOCUS)),
        ControlId::Focus => Value(Camera(CC_FOCUS)),
        ControlId::Zoom => Value(Camera(CC_ZOOM)),
        ControlId::Pan => Value(Camera(CC_PAN)),
        ControlId::Tilt => Value(Camera(CC_TILT)),
        ControlId::Brightness => Value(ProcAmp(VP_BRIGHTNESS)),
        ControlId::Contrast => Value(ProcAmp(VP_CONTRAST)),
        ControlId::Hue => Value(ProcAmp(VP_HUE)),
        ControlId::Saturation => Value(ProcAmp(VP_SATURATION)),
        ControlId::Sharpness => Value(ProcAmp(VP_SHARPNESS)),
        ControlId::Gamma => Value(ProcAmp(VP_GAMMA)),
        ControlId::WhiteBalanceAuto => AutoFlag(ProcAmp(VP_WHITE_BALANCE)),
        ControlId::WhiteBalanceTemperature => Value(ProcAmp(VP_WHITE_BALANCE)),
        ControlId::BacklightCompensation => Value(ProcAmp(VP_BACKLIGHT)),
        ControlId::Gain => Value(ProcAmp(VP_GAIN)),
        ControlId::PowerLineFrequency => Value(ProcAmp(VP_POWERLINE)),
    }
}

fn unit(id: ControlId) -> Option<Unit> {
    match id {
        ControlId::ExposureTime => Some(Unit::Log2Seconds),
        ControlId::WhiteBalanceTemperature => Some(Unit::Kelvin),
        _ => None,
    }
}

fn os(e: windows::core::Error) -> Error {
    Error::Os(e.message().to_string())
}

struct Device {
    info: CameraInfo,
    filter: IBaseFilter,
}

struct Range {
    min: i32,
    max: i32,
    step: i32,
    default: i32,
    caps: i32,
}

impl Device {
    fn camera(&self) -> Option<IAMCameraControl> {
        self.filter.cast().ok()
    }
    fn procamp(&self) -> Option<IAMVideoProcAmp> {
        self.filter.cast().ok()
    }

    fn range(&self, t: Target) -> Option<Range> {
        let (mut min, mut max, mut step, mut default, mut caps) = (0, 0, 0, 0, 0);
        let ok = unsafe {
            match t {
                Target::Camera(p) => self
                    .camera()?
                    .GetRange(p, &mut min, &mut max, &mut step, &mut default, &mut caps)
                    .is_ok(),
                Target::ProcAmp(p) => self
                    .procamp()?
                    .GetRange(p, &mut min, &mut max, &mut step, &mut default, &mut caps)
                    .is_ok(),
            }
        };
        ok.then_some(Range { min, max, step, default, caps })
    }

    fn read(&self, t: Target) -> Result<(i32, i32)> {
        let (mut value, mut flags) = (0, 0);
        unsafe {
            match t {
                Target::Camera(p) => self
                    .camera()
                    .ok_or(Error::Unsupported("camera control"))?
                    .Get(p, &mut value, &mut flags)
                    .map_err(os)?,
                Target::ProcAmp(p) => self
                    .procamp()
                    .ok_or(Error::Unsupported("video proc amp"))?
                    .Get(p, &mut value, &mut flags)
                    .map_err(os)?,
            }
        }
        Ok((value, flags))
    }

    fn write(&self, t: Target, value: i32, flags: i32) -> Result<()> {
        unsafe {
            match t {
                Target::Camera(p) => self
                    .camera()
                    .ok_or(Error::Unsupported("camera control"))?
                    .Set(p, value, flags)
                    .map_err(os),
                Target::ProcAmp(p) => self
                    .procamp()
                    .ok_or(Error::Unsupported("video proc amp"))?
                    .Set(p, value, flags)
                    .map_err(os),
            }
        }
    }
}

fn read_prop(bag: &IPropertyBag, name: &str) -> Option<String> {
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let mut var = VARIANT::default();
    unsafe { bag.Read(PCWSTR(wide.as_ptr()), &mut var, None) }.ok()?;
    BSTR::try_from(&var).ok().map(|b| String::from_utf16_lossy(&b))
}

/// Estrae vid e pid da un DevicePath tipo `\\?\usb#vid_046d&pid_085c&mi_00#...`.
fn parse_ids(path: &str) -> (Option<u16>, Option<u16>) {
    let lower = path.to_ascii_lowercase();
    let grab = |key: &str| {
        lower
            .find(key)
            .and_then(|i| lower.get(i + key.len()..i + key.len() + 4))
            .and_then(|h| u16::from_str_radix(h, 16).ok())
    };
    (grab("vid_"), grab("pid_"))
}

fn enumerate() -> Result<Vec<Device>> {
    unsafe {
        // Puo restituire RPC_E_CHANGED_MODE se il thread e gia inizializzato
        // in STA (es. dentro l'interfaccia): va bene lo stesso.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let dev_enum: ICreateDevEnum =
            CoCreateInstance(&CLSID_SYSTEM_DEVICE_ENUM, None, CLSCTX_INPROC_SERVER).map_err(os)?;
        let mut monikers: Option<IEnumMoniker> = None;
        dev_enum
            .CreateClassEnumerator(&CLSID_VIDEO_INPUT_DEVICE_CATEGORY, &mut monikers, 0)
            .map_err(os)?;
        // S_FALSE e nessun enumeratore: nessuna camera.
        let Some(monikers) = monikers else { return Ok(vec![]) };

        let mut out = Vec::new();
        loop {
            let mut slot: [Option<IMoniker>; 1] = [None];
            let mut fetched = 0u32;
            if monikers.Next(&mut slot, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(moniker) = slot[0].take() else { break };
            let Ok(bag) = moniker.BindToStorage::<_, _, IPropertyBag>(None, None) else {
                continue;
            };
            let name = read_prop(&bag, "FriendlyName").unwrap_or_else(|| "Webcam".into());
            let path = read_prop(&bag, "DevicePath");
            let Ok(filter) = moniker.BindToObject::<_, _, IBaseFilter>(None, None) else {
                continue;
            };
            let (vendor_id, product_id) = path.as_deref().map(parse_ids).unwrap_or((None, None));
            let id = path.unwrap_or_else(|| format!("name:{name}"));
            out.push(Device {
                info: CameraInfo { id, name, vendor_id, product_id },
                filter,
            });
        }
        Ok(out)
    }
}

fn find(camera_id: &str) -> Result<Device> {
    enumerate()?
        .into_iter()
        .find(|d| d.info.id == camera_id)
        .ok_or_else(|| Error::CameraNotFound(camera_id.into()))
}

pub fn list_cameras() -> Result<Vec<CameraInfo>> {
    Ok(enumerate()?.into_iter().map(|d| d.info).collect())
}

fn info_for(dev: &Device, id: ControlId) -> Option<ControlInfo> {
    match mapping(id) {
        Mapping::AutoFlag(t) => {
            let r = dev.range(t)?;
            if r.caps & FLAG_AUTO == 0 {
                return None;
            }
            let auto = dev.read(t).map(|(_, f)| f & FLAG_AUTO != 0).unwrap_or(false);
            let kind = if id == ControlId::AutoExposureMode {
                let mut options = vec![MenuOption { value: 1, key: "auto".into() }];
                if r.caps & FLAG_MANUAL != 0 {
                    options.insert(0, MenuOption { value: 0, key: "manual".into() });
                }
                ControlKind::Menu { options, default: 1 }
            } else {
                ControlKind::Bool { default: true }
            };
            Some(ControlInfo { id, kind, value: auto as i64, unit: None, read_only: false })
        }
        Mapping::Value(t) => {
            let r = dev.range(t)?;
            let value = dev.read(t).map(|(v, _)| v as i64).unwrap_or(r.default as i64);
            let kind = if id == ControlId::PowerLineFrequency {
                let keys = ["disabled", "50hz", "60hz", "auto"];
                let options = (r.min..=r.max)
                    .filter_map(|v| keys.get(v as usize).map(|k| MenuOption { value: v as i64, key: (*k).into() }))
                    .collect();
                ControlKind::Menu { options, default: r.default as i64 }
            } else {
                ControlKind::Range {
                    min: r.min as i64,
                    max: r.max as i64,
                    step: r.step.max(1) as i64,
                    default: r.default as i64,
                }
            };
            Some(ControlInfo {
                id,
                kind,
                value,
                unit: unit(id),
                read_only: r.caps & (FLAG_AUTO | FLAG_MANUAL) == FLAG_AUTO,
            })
        }
    }
}

pub fn controls(camera_id: &str) -> Result<Vec<ControlInfo>> {
    let dev = find(camera_id)?;
    Ok(ControlId::ALL.into_iter().filter_map(|id| info_for(&dev, id)).collect())
}

pub fn get(camera_id: &str, id: ControlId) -> Result<i64> {
    let dev = find(camera_id)?;
    match mapping(id) {
        Mapping::AutoFlag(t) => Ok((dev.read(t)?.1 & FLAG_AUTO != 0) as i64),
        Mapping::Value(t) => Ok(dev.read(t)?.0 as i64),
    }
}

pub fn set(camera_id: &str, id: ControlId, value: i64) -> Result<()> {
    let dev = find(camera_id)?;
    match mapping(id) {
        Mapping::AutoFlag(t) => {
            let (current, _) = dev.read(t)?;
            let flags = if value != 0 { FLAG_AUTO } else { FLAG_MANUAL };
            dev.write(t, current, flags)?;
            if value == 0 {
                if let Ok((_, now)) = dev.read(t) {
                    if now & FLAG_AUTO != 0 {
                        return Err(Error::Os(format!(
                            "la camera non accetta il manuale per {}",
                            id.as_str()
                        )));
                    }
                }
            }
            Ok(())
        }
        Mapping::Value(t) => {
            // Scrivere un valore implica il manuale, come fanno le app native.
            dev.write(t, value as i32, FLAG_MANUAL)?;
            // Alcune webcam rispondono S_OK ma ignorano il valore (es. tornano
            // subito in automatico): lo verifichiamo rileggendo.
            if let Ok((now, flags)) = dev.read(t) {
                if now as i64 != value && flags & FLAG_AUTO != 0 {
                    return Err(Error::Os(format!(
                        "la camera ha ignorato il valore di {} e resta in automatico",
                        id.as_str()
                    )));
                }
            }
            Ok(())
        }
    }
}

/// Modi video dal pin di cattura: IAMStreamConfig::GetStreamCaps.
pub fn video_modes(camera_id: &str) -> Result<Vec<crate::VideoMode>> {
    use windows::Win32::Media::DirectShow::{IAMStreamConfig, IPin, PINDIR_OUTPUT};
    use windows::Win32::Media::MediaFoundation::{
        AM_MEDIA_TYPE, FORMAT_VideoInfo, FORMAT_VideoInfo2, VIDEOINFOHEADER, VIDEOINFOHEADER2,
    };
    use windows::Win32::System::Com::CoTaskMemFree;

    let dev = find(camera_id)?;
    let mut modes = Vec::new();
    unsafe {
        let pins = dev.filter.EnumPins().map_err(os)?;
        loop {
            let mut slot: [Option<IPin>; 1] = [None];
            let mut fetched = 0u32;
            if pins.Next(&mut slot, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(pin) = slot[0].take() else { break };
            if pin.QueryDirection().ok() != Some(PINDIR_OUTPUT) {
                continue;
            }
            let Ok(config) = pin.cast::<IAMStreamConfig>() else { continue };
            let (mut count, mut size) = (0i32, 0i32);
            if config.GetNumberOfCapabilities(&mut count, &mut size).is_err() {
                continue;
            }
            let mut caps = vec![0u8; size.max(128) as usize];
            for i in 0..count {
                let mut mt: *mut AM_MEDIA_TYPE = std::ptr::null_mut();
                if config.GetStreamCaps(i, &mut mt, caps.as_mut_ptr()).is_err() || mt.is_null() {
                    continue;
                }
                let m = &*mt;
                let parsed = if m.formattype == FORMAT_VideoInfo && !m.pbFormat.is_null()
                    && m.cbFormat as usize >= std::mem::size_of::<VIDEOINFOHEADER>()
                {
                    let v = &*(m.pbFormat as *const VIDEOINFOHEADER);
                    Some((v.bmiHeader.biWidth, v.bmiHeader.biHeight, v.AvgTimePerFrame))
                } else if m.formattype == FORMAT_VideoInfo2 && !m.pbFormat.is_null()
                    && m.cbFormat as usize >= std::mem::size_of::<VIDEOINFOHEADER2>()
                {
                    let v = &*(m.pbFormat as *const VIDEOINFOHEADER2);
                    Some((v.bmiHeader.biWidth, v.bmiHeader.biHeight, v.AvgTimePerFrame))
                } else {
                    None
                };
                if let Some((w, h, avg)) = parsed {
                    // Il sottotipo video ha il FourCC nei primi 4 byte del GUID.
                    let fourcc = String::from_utf8_lossy(&m.subtype.data1.to_le_bytes()).trim().to_string();
                    modes.push(crate::VideoMode {
                        width: w.unsigned_abs(),
                        height: h.unsigned_abs(),
                        fps: (avg > 0).then(|| (10_000_000f64 / avg as f64) as f32),
                        format: fourcc,
                    });
                }
                if !m.pbFormat.is_null() {
                    CoTaskMemFree(Some(m.pbFormat as *const _));
                }
                // Rilascia l'eventuale IUnknown del media type, poi la struttura.
                std::mem::ManuallyDrop::drop(&mut (*mt).pUnk);
                CoTaskMemFree(Some(mt as *const _));
            }
            break; // il primo pin di uscita e quello di cattura
        }
    }
    Ok(modes)
}
