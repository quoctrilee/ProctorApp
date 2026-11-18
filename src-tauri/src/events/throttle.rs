use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::model::RawEvent;

/// Throttle state for a single (type, key) pair
struct ThrottleEntry {
    window_start: Instant,
    suppressed: u32,
}

/// Throttle / coalesce repeated events within a time window.
/// Default window: 1 second for SHORTCUT_BLOCKED, KEY_BLOCKED,
/// CONTEXT_MENU_BLOCKED, CLIPBOARD_BLOCKED, MOUSE_LEFT_WINDOW.
pub struct Throttle {
    state: Arc<Mutex<HashMap<String, ThrottleEntry>>>,
    window: Duration,
}

impl Throttle {
    pub fn new(window_ms: u64) -> Self {
        Self {
            state: Arc::new(Mutex::new(HashMap::new())),
            window: Duration::from_millis(window_ms),
        }
    }

    /// Default throttle window (1 second)
    pub fn default_window() -> Self {
        Self::new(1000)
    }

    /// Returns true if the event should be emitted, with updated suppressed count.
    /// Mutates the event payload to inject `suppressed` if > 0.
    pub fn should_emit(&self, event: &mut RawEvent) -> bool {
        // Only throttle events with a throttle_key
        let key = match &event.throttle_key {
            Some(k) => format!("{}:{}", event.event_type, k),
            None => return true,
        };

        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();

        if let Some(entry) = state.get_mut(&key) {
            if now.duration_since(entry.window_start) < self.window {
                // Within window: suppress
                entry.suppressed += 1;
                return false;
            } else {
                // Window expired: emit with suppressed count from previous window
                let suppressed = entry.suppressed;
                entry.window_start = now;
                entry.suppressed = 0;

                if suppressed > 0 {
                    if let Some(payload) = event.payload.as_object_mut() {
                        payload.insert(
                            "suppressed".into(),
                            serde_json::Value::Number(serde_json::Number::from(suppressed)),
                        );
                    }
                }
                return true;
            }
        }

        // First occurrence: start window
        state.insert(
            key,
            ThrottleEntry {
                window_start: now,
                suppressed: 0,
            },
        );
        true
    }
}

/// Event types that use throttling (1s window)
pub const THROTTLED_TYPES: &[&str] = &[
    "SHORTCUT_BLOCKED",
    "KEY_BLOCKED",
    "CONTEXT_MENU_BLOCKED",
    "CLIPBOARD_BLOCKED",
    "MOUSE_LEFT_WINDOW",
];

pub fn is_throttled_type(event_type: &str) -> bool {
    THROTTLED_TYPES.contains(&event_type)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::model::{EventSource, RawEvent, Severity};
    use serde_json::json;

    fn make_event(event_type: &str, key: Option<&str>) -> RawEvent {
        RawEvent {
            event_type: event_type.into(),
            source: EventSource::Os,
            severity: Severity::Info,
            ts: 0,
            mono_ms: 0,
            payload: json!({}),
            throttle_key: key.map(|k| k.into()),
        }
    }

    #[test]
    fn test_no_throttle_key_always_emits() {
        let throttle = Throttle::new(1000);
        let mut e = make_event("SESSION_STARTED", None);
        assert!(throttle.should_emit(&mut e));
        assert!(throttle.should_emit(&mut e));
    }

    #[test]
    fn test_throttle_suppresses_within_window() {
        let throttle = Throttle::new(2000);
        let mut e1 = make_event("SHORTCUT_BLOCKED", Some("Alt+Tab"));
        let mut e2 = make_event("SHORTCUT_BLOCKED", Some("Alt+Tab"));
        let mut e3 = make_event("SHORTCUT_BLOCKED", Some("Alt+Tab"));

        assert!(throttle.should_emit(&mut e1));  // first: emit
        assert!(!throttle.should_emit(&mut e2)); // within window: suppress
        assert!(!throttle.should_emit(&mut e3)); // still within window: suppress
    }

    #[test]
    fn test_different_keys_independent() {
        let throttle = Throttle::new(2000);
        let mut e1 = make_event("SHORTCUT_BLOCKED", Some("Alt+Tab"));
        let mut e2 = make_event("SHORTCUT_BLOCKED", Some("Alt+F4"));

        assert!(throttle.should_emit(&mut e1));
        assert!(throttle.should_emit(&mut e2));
    }

    #[test]
    fn test_suppressed_count_added_on_next_emit() {
        let throttle = Throttle::new(1); // 1ms window - will expire quickly
        let mut e1 = make_event("SHORTCUT_BLOCKED", Some("Alt+Tab"));
        assert!(throttle.should_emit(&mut e1));

        // Suppress some within window
        {
            let mut state = throttle.state.lock().unwrap();
            let key = "SHORTCUT_BLOCKED:Alt+Tab";
            if let Some(entry) = state.get_mut(key) {
                entry.suppressed = 5;
                // Expire the window manually
                entry.window_start = Instant::now() - Duration::from_millis(100);
            }
        }

        // Next emit should include suppressed count
        let mut e2 = make_event("SHORTCUT_BLOCKED", Some("Alt+Tab"));
        assert!(throttle.should_emit(&mut e2));
        assert_eq!(e2.payload["suppressed"], 5);
    }
}
