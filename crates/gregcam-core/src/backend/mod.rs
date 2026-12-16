#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use self::windows::*;

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod unsupported {
    use crate::{CameraInfo, ControlId, ControlInfo, Error, Result};
    pub fn list_cameras() -> Result<Vec<CameraInfo>> { Ok(vec![]) }
    pub fn controls(id: &str) -> Result<Vec<ControlInfo>> { Err(Error::CameraNotFound(id.into())) }
    pub fn get(id: &str, _: ControlId) -> Result<i64> { Err(Error::CameraNotFound(id.into())) }
    pub fn set(id: &str, _: ControlId, _: i64) -> Result<()> { Err(Error::CameraNotFound(id.into())) }
}
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub use unsupported::*;
