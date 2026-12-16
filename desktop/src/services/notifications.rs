use crate::models::measurement::SensorStatus;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationKind {
    Dry,
    Wet,
    Recovered,
    SensorError,
    Disconnected,
}

#[derive(Debug)]
pub struct NotificationManager {
    last_dry: Option<Instant>,
    last_wet: Option<Instant>,
    last_recovered: Option<Instant>,
    last_error: Option<Instant>,
    last_disconnect: Option<Instant>,
    pub cooldown: Duration,
    pub enabled: bool,
    pub notify_dry: bool,
    pub notify_wet: bool,
    pub notify_recovered: bool,
    pub notify_sensor_error: bool,
    pub notify_disconnect: bool,
    last_status: Option<SensorStatus>,
}

impl Default for NotificationManager {
    fn default() -> Self {
        Self {
            last_dry: None,
            last_wet: None,
            last_recovered: None,
            last_error: None,
            last_disconnect: None,
            cooldown: Duration::from_secs(300),
            enabled: true,
            notify_dry: true,
            notify_wet: true,
            notify_recovered: true,
            notify_sensor_error: true,
            notify_disconnect: true,
            last_status: None,
        }
    }
}

impl NotificationManager {
    pub fn set_cooldown_secs(&mut self, secs: u64) {
        self.cooldown = Duration::from_secs(secs);
    }

    pub fn evaluate_measurement(
        &mut self,
        status: SensorStatus,
        moisture_percent: u8,
    ) -> Option<(NotificationKind, String)> {
        if !self.enabled {
            self.last_status = Some(status);
            return None;
        }

        let now = Instant::now();
        let mut result = None;

        match status {
            SensorStatus::Dry => {
                if self.notify_dry && self.should_fire(self.last_dry, now) {
                    self.last_dry = Some(now);
                    result = Some((
                        NotificationKind::Dry,
                        format!(
                            "Moisture is {moisture_percent}%, at or below the dry threshold. Check the soil and water if it feels dry."
                        ),
                    ));
                }
            }
            SensorStatus::Wet => {
                if self.notify_wet && self.should_fire(self.last_wet, now) {
                    self.last_wet = Some(now);
                    result = Some((
                        NotificationKind::Wet,
                        format!(
                            "Moisture is {moisture_percent}%, at or above the too-wet threshold. Pause watering and check drainage."
                        ),
                    ));
                }
            }
            SensorStatus::Ok => {
                let was_outside_range = matches!(
                    self.last_status,
                    Some(SensorStatus::Dry | SensorStatus::Wet)
                );
                if was_outside_range
                    && self.notify_recovered
                    && self.should_fire(self.last_recovered, now)
                {
                    self.last_recovered = Some(now);
                    result = Some((
                        NotificationKind::Recovered,
                        format!(
                            "Moisture is now {moisture_percent}% and is no longer flagged dry or too wet."
                        ),
                    ));
                }
            }
            SensorStatus::Disconnected
            | SensorStatus::OutOfRange
            | SensorStatus::CalibrationInvalid
            | SensorStatus::Unknown => {
                if self.notify_sensor_error && self.should_fire(self.last_error, now) {
                    self.last_error = Some(now);
                    let message = match status {
                        SensorStatus::Disconnected => {
                            "Probe appears disconnected. Check its wiring and placement."
                        }
                        SensorStatus::OutOfRange => {
                            "Probe reading is out of range. Check the probe and wiring."
                        }
                        SensorStatus::CalibrationInvalid => {
                            "Calibration is invalid. Set valid dry and wet calibration points."
                        }
                        SensorStatus::Unknown => {
                            "Sensor status is unknown. Refresh the reading and check the probe."
                        }
                        _ => unreachable!(),
                    };
                    result = Some((NotificationKind::SensorError, message.to_string()));
                }
            }
        }

        self.last_status = Some(status);
        result
    }

    pub fn evaluate_disconnect(&mut self) -> Option<(NotificationKind, String)> {
        if !self.enabled || !self.notify_disconnect {
            return None;
        }
        let now = Instant::now();
        if self.should_fire(self.last_disconnect, now) {
            self.last_disconnect = Some(now);
            return Some((
                NotificationKind::Disconnected,
                "SoilSense device disconnected.".to_string(),
            ));
        }
        None
    }

    fn should_fire(&self, last: Option<Instant>, now: Instant) -> bool {
        match last {
            None => true,
            Some(t) => now.duration_since(t) >= self.cooldown,
        }
    }
}

#[allow(dead_code)]
pub fn show_local_notification(title: &str, body: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        show_windows_toast(title, body)
    }
    #[cfg(not(target_os = "windows"))]
    {
        log::info!("Notification (stub): {title} - {body}");
        let _ = (title, body);
        Ok(())
    }
}

#[cfg(target_os = "windows")]
fn show_windows_toast(title: &str, body: &str) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};

    let xml = format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        xml_escape(title),
        xml_escape(body)
    );
    let doc = XmlDocument::new().map_err(|e| format!("Toast XML doc failed: {e}"))?;
    doc.LoadXml(&HSTRING::from(xml))
        .map_err(|e| format!("Toast XML load failed: {e}"))?;
    let toast = ToastNotification::CreateToastNotification(&doc)
        .map_err(|e| format!("Toast create failed: {e}"))?;
    // Use the PowerShell app ID as a generic fallback that is commonly registered on Windows.
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(
        "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe",
    ))
    .map_err(|e| format!("Toast notifier failed: {e}"))?;
    notifier
        .Show(&toast)
        .map_err(|e| format!("Toast show failed: {e}"))?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_notification_fires_once_then_cooldown() {
        let mut n = NotificationManager {
            cooldown: Duration::from_secs(3600),
            ..Default::default()
        };
        let first = n.evaluate_measurement(SensorStatus::Dry, 18);
        let (kind, message) = first.unwrap();
        assert_eq!(kind, NotificationKind::Dry);
        assert!(message.contains("18%"));
        assert!(message.contains("water if it feels dry"));
        let second = n.evaluate_measurement(SensorStatus::Dry, 18);
        assert!(second.is_none());
    }

    #[test]
    fn too_wet_alert_includes_current_moisture() {
        let mut n = NotificationManager::default();
        let (kind, message) = n.evaluate_measurement(SensorStatus::Wet, 91).unwrap();
        assert_eq!(kind, NotificationKind::Wet);
        assert!(message.contains("91%"));
        assert!(message.contains("too-wet threshold"));
    }

    #[test]
    fn recovery_after_dry_or_too_wet() {
        let mut n = NotificationManager {
            cooldown: Duration::from_secs(0),
            ..Default::default()
        };
        let _ = n.evaluate_measurement(SensorStatus::Dry, 18);
        let rec = n.evaluate_measurement(SensorStatus::Ok, 42);
        assert!(rec.is_some());
        assert_eq!(rec.unwrap().0, NotificationKind::Recovered);

        let _ = n.evaluate_measurement(SensorStatus::Wet, 90);
        let rec = n.evaluate_measurement(SensorStatus::Ok, 75);
        assert_eq!(rec.unwrap().0, NotificationKind::Recovered);
    }

    #[test]
    fn sensor_fault_copy_does_not_read_like_a_moisture_alert() {
        let mut n = NotificationManager::default();
        let (kind, message) = n
            .evaluate_measurement(SensorStatus::Disconnected, 0)
            .unwrap();
        assert_eq!(kind, NotificationKind::SensorError);
        assert!(message.contains("Probe appears disconnected"));
        assert!(!message.contains("0%"));
    }
}
