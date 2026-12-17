//! Windows toast notification rendering and per-node/session cooldown policy.
//!
//! Dry-soil alert decisions live in `telemetry::alerts`; this module only
//! renders notifications and provides small cooldown helpers for session
//! events (sensor errors, disconnects).

use std::collections::HashMap;

/// Show a local Windows toast notification.
///
/// On non-Windows builds this is a no-op log line (the app is Windows-native;
/// the stub exists so the crate compiles/tests on Linux CI).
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

/// Per-key cooldown gate: returns true when an event for `key` may fire at
/// `now_ms` given `cooldown_ms`, and records the time when it does.
#[derive(Debug, Default)]
pub struct CooldownGate {
    last: HashMap<String, i64>,
}

impl CooldownGate {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn allow(&mut self, key: &str, cooldown_ms: i64, now_ms: i64) -> bool {
        match self.last.get(key) {
            None => {
                self.last.insert(key.to_string(), now_ms);
                true
            }
            Some(last) if now_ms.saturating_sub(*last) >= cooldown_ms => {
                self.last.insert(key.to_string(), now_ms);
                true
            }
            Some(_) => false,
        }
    }

    pub fn reset(&mut self, key: &str) {
        self.last.remove(key);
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
    // Use the PowerShell app ID as a generic fallback that is commonly
    // registered on Windows (see ISSUES.md ISS-004).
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
    fn cooldown_gate_blocks_then_allows() {
        let mut g = CooldownGate::new();
        assert!(g.allow("node-a", 60_000, 0));
        assert!(!g.allow("node-a", 60_000, 30_000));
        assert!(g.allow("node-a", 60_000, 60_000));
        assert!(g.allow("node-b", 60_000, 60_000));
    }

    #[test]
    fn reset_clears_gate() {
        let mut g = CooldownGate::new();
        assert!(g.allow("n", 60_000, 0));
        assert!(!g.allow("n", 60_000, 1_000));
        g.reset("n");
        assert!(g.allow("n", 60_000, 1_000));
    }
}
