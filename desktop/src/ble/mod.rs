pub mod protocol;

#[cfg(target_os = "windows")]
pub mod windows_ble;

#[cfg(target_os = "windows")]
pub use windows_ble::*;

#[cfg(not(target_os = "windows"))]
pub mod stub;

#[cfg(not(target_os = "windows"))]
pub use stub::*;
