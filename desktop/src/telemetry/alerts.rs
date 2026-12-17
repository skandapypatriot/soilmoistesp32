//! Dry-soil threshold evaluation with per-node alert cooldowns.
//!
//! A node is considered **dry** when a valid reading falls below its
//! configured threshold, and **recovered** once it climbs back above the
//! threshold plus a small hysteresis band (prevents flapping right at the
//! edge). Alerts fire on the dry transition and then at most once per the
//! node's cooldown window while the node stays dry, so repeated BLE
//! notifications never flood Windows.

use std::collections::HashMap;

/// Hysteresis (in moisture %) required above the threshold to count as
/// recovered. Documented so behavior is predictable.
pub const RECOVERY_HYSTERESIS: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertEvent {
    Dry { moisture: u8, threshold: u8 },
    Recovered { moisture: u8, threshold: u8 },
}

#[derive(Debug, Default)]
struct NodeAlertState {
    dry: bool,
    last_alert_ms: i64,
}

#[derive(Debug, Default)]
pub struct AlertMonitor {
    states: HashMap<String, NodeAlertState>,
}

impl AlertMonitor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Evaluate one reading for a node. `now_ms` is injected for testability.
    /// Invalid readings are ignored (no alert state changes).
    #[allow(clippy::too_many_arguments)]
    pub fn evaluate(
        &mut self,
        node_id: &str,
        threshold: u8,
        alert_enabled: bool,
        cooldown_secs: u64,
        moisture: u8,
        valid: bool,
        now_ms: i64,
    ) -> Option<AlertEvent> {
        if !valid {
            return None;
        }
        let state = self.states.entry(node_id.to_string()).or_default();

        if moisture < threshold {
            let was_dry = state.dry;
            state.dry = true;
            if !alert_enabled {
                return None;
            }
            let cooldown_ok = !was_dry
                || now_ms.saturating_sub(state.last_alert_ms)
                    >= (cooldown_secs.saturating_mul(1000) as i64);
            if cooldown_ok {
                state.last_alert_ms = now_ms;
                return Some(AlertEvent::Dry {
                    moisture,
                    threshold,
                });
            }
            None
        } else if moisture >= threshold.saturating_add(RECOVERY_HYSTERESIS) {
            let was_dry = state.dry;
            state.dry = false;
            if was_dry && alert_enabled {
                return Some(AlertEvent::Recovered {
                    moisture,
                    threshold,
                });
            }
            None
        } else {
            // Inside the hysteresis band: stay in the previous state.
            None
        }
    }

    pub fn reset(&mut self, node_id: &str) {
        self.states.remove(node_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_fires_once_then_respects_cooldown() {
        let mut m = AlertMonitor::new();
        let ev = m.evaluate("n", 30, true, 1800, 20, true, 1_000);
        assert_eq!(
            ev,
            Some(AlertEvent::Dry {
                moisture: 20,
                threshold: 30
            })
        );
        // Still dry 1 minute later: suppressed by cooldown.
        let ev = m.evaluate("n", 30, true, 1800, 19, true, 61_000);
        assert_eq!(ev, None);
        // Still dry after cooldown elapsed: fires again.
        let ev = m.evaluate("n", 30, true, 1800, 18, true, 1_801_000);
        assert_eq!(
            ev,
            Some(AlertEvent::Dry {
                moisture: 18,
                threshold: 30
            })
        );
    }

    #[test]
    fn recovery_requires_hysteresis_and_previous_dry() {
        let mut m = AlertMonitor::new();
        m.evaluate("n", 30, true, 60, 20, true, 0);
        // 32 is inside the hysteresis band (30..35): no event, still dry.
        assert_eq!(m.evaluate("n", 30, true, 60, 32, true, 1_000), None);
        // 35 = threshold + hysteresis: recovered.
        assert_eq!(
            m.evaluate("n", 30, true, 60, 35, true, 2_000),
            Some(AlertEvent::Recovered {
                moisture: 35,
                threshold: 30
            })
        );
        // Going dry again after recovery fires immediately (no cooldown wait
        // because it is a fresh transition).
        assert_eq!(
            m.evaluate("n", 30, true, 1800, 10, true, 3_000),
            Some(AlertEvent::Dry {
                moisture: 10,
                threshold: 30
            })
        );
    }

    #[test]
    fn disabled_alerts_never_fire() {
        let mut m = AlertMonitor::new();
        assert_eq!(m.evaluate("n", 30, false, 0, 5, true, 0), None);
        // State still tracks dryness internally.
        assert_eq!(
            m.evaluate("n", 30, true, 0, 5, true, 1_000),
            Some(AlertEvent::Dry {
                moisture: 5,
                threshold: 30
            })
        );
    }

    #[test]
    fn invalid_readings_are_ignored() {
        let mut m = AlertMonitor::new();
        assert_eq!(m.evaluate("n", 30, true, 0, 0, false, 0), None);
    }
}
