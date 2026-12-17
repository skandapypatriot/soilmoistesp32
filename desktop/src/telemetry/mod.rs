//! Telemetry domain: parsed readings, per-node history, dry-alert policy.

pub mod alerts;
pub mod history;
pub mod reading;

pub use alerts::{AlertEvent, AlertMonitor, RECOVERY_HYSTERESIS};
pub use history::{HistoryStore, TrendRange};
pub use reading::{MeasurementSnapshot, Reading, SensorStatus};
