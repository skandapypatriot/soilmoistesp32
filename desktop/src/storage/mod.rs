//! Portable local persistence (config + per-node history).

pub mod config;
pub mod local_store;

pub use config::{AppConfig, AppPreferences, DeviceConfig, NodeConfig};
pub use local_store::LocalStore;
