//! Per-node measurement history with windowing and simple analytics.

use crate::telemetry::reading::Reading;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrendRange {
    OneHour,
    SixHours,
    OneDay,
    SevenDays,
}

impl TrendRange {
    pub const ALL: [TrendRange; 4] = [
        TrendRange::OneHour,
        TrendRange::SixHours,
        TrendRange::OneDay,
        TrendRange::SevenDays,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::OneHour => "1H",
            Self::SixHours => "6H",
            Self::OneDay => "24H",
            Self::SevenDays => "7D",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::OneHour => "1 hour",
            Self::SixHours => "6 hours",
            Self::OneDay => "24 hours",
            Self::SevenDays => "7 days",
        }
    }

    pub fn duration_secs(self) -> i64 {
        match self {
            Self::OneHour => 3600,
            Self::SixHours => 6 * 3600,
            Self::OneDay => 24 * 3600,
            Self::SevenDays => 7 * 24 * 3600,
        }
    }
}

/// In-memory history, one bounded ring buffer per node.
pub struct HistoryStore {
    per_node: HashMap<String, Vec<Reading>>,
    max_points: usize,
}

impl HistoryStore {
    pub fn new(max_points: usize) -> Self {
        Self {
            per_node: HashMap::new(),
            max_points: max_points.max(10),
        }
    }

    pub fn max_points(&self) -> usize {
        self.max_points
    }

    pub fn set_max_points(&mut self, max_points: usize) {
        self.max_points = max_points.max(10);
        for buf in self.per_node.values_mut() {
            Self::trim(buf, self.max_points);
        }
    }

    pub fn ensure_node(&mut self, node_id: &str) {
        self.per_node.entry(node_id.to_string()).or_default();
    }

    pub fn push(&mut self, node_id: &str, reading: Reading) {
        let buf = self.per_node.entry(node_id.to_string()).or_default();
        buf.push(reading);
        Self::trim(buf, self.max_points);
    }

    pub fn get(&self, node_id: &str) -> &[Reading] {
        self.per_node
            .get(node_id)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    pub fn remove(&mut self, node_id: &str) {
        self.per_node.remove(node_id);
    }

    pub fn node_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.per_node.keys().cloned().collect();
        ids.sort();
        ids
    }

    pub fn total_len(&self) -> usize {
        self.per_node.values().map(|v| v.len()).sum()
    }

    /// Readings for a node inside the trailing `range` window ending at
    /// `now_ms`. Readings without a parseable timestamp are kept (they are
    /// usually recent) only when the window cannot be evaluated.
    pub fn range(&self, node_id: &str, range: TrendRange, now_ms: i64) -> Vec<Reading> {
        let cutoff = now_ms - range.duration_secs() * 1000;
        self.get(node_id)
            .iter()
            .filter(|r| match r.epoch_ms() {
                Some(t) => t >= cutoff,
                None => true,
            })
            .cloned()
            .collect()
    }

    /// Mean moisture over the last 24 h for a node (None when no data).
    pub fn daily_average(&self, node_id: &str, now_ms: i64) -> Option<f32> {
        let readings = self.range(node_id, TrendRange::OneDay, now_ms);
        if readings.is_empty() {
            return None;
        }
        let sum: u32 = readings.iter().map(|r| r.moisture_percent as u32).sum();
        Some(sum as f32 / readings.len() as f32)
    }

    fn trim(buf: &mut Vec<Reading>, max_points: usize) {
        if buf.len() > max_points {
            let excess = buf.len() - max_points;
            buf.drain(0..excess);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::reading::SensorStatus;

    fn reading(ms: i64, moisture: u8) -> Reading {
        let mut r = Reading::now(moisture, 2000, SensorStatus::Ok, true);
        r.received_ms = ms as u64;
        r
    }

    #[test]
    fn push_trims_to_max() {
        let mut h = HistoryStore::new(10);
        for i in 0..25 {
            h.push("node-a", reading(1_000_000 + i, 50));
        }
        assert_eq!(h.get("node-a").len(), 10);
    }

    #[test]
    fn range_filters_by_window() {
        let mut h = HistoryStore::new(100);
        let now = 1_700_000_000_000i64;
        h.push("n", reading(now - 2 * 3600 * 1000, 40)); // 2 h old
        h.push("n", reading(now - 30 * 60 * 1000, 42)); // 30 min old
        let recent = h.range("n", TrendRange::OneHour, now);
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].moisture_percent, 42);
        let day = h.range("n", TrendRange::OneDay, now);
        assert_eq!(day.len(), 2);
    }

    #[test]
    fn daily_average() {
        let mut h = HistoryStore::new(100);
        let now = 1_700_000_000_000i64;
        h.push("n", reading(now - 1000, 40));
        h.push("n", reading(now - 2000, 60));
        assert_eq!(h.daily_average("n", now), Some(50.0));
        assert_eq!(h.daily_average("empty", now), None);
    }
}
