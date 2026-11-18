use std::time::Duration;

/// Exponential backoff with jitter for reconnection.
/// Start: 1s, doubles each attempt, max: 30s, jitter ±20%.
pub struct Backoff {
    current_ms: u64,
    min_ms: u64,
    max_ms: u64,
    jitter_pct: f64,
}

impl Backoff {
    pub fn new() -> Self {
        Self {
            current_ms: 1000,
            min_ms: 1000,
            max_ms: 30_000,
            jitter_pct: 0.2,
        }
    }

    /// Get the next backoff duration and advance the state.
    pub fn next(&mut self) -> Duration {
        let base = self.current_ms;
        // Apply jitter ±20%
        let jitter = (base as f64 * self.jitter_pct * (rand_jitter() - 0.5) * 2.0) as i64;
        let ms = (base as i64 + jitter).max(self.min_ms as i64) as u64;

        // Advance for next call
        self.current_ms = (self.current_ms * 2).min(self.max_ms);

        Duration::from_millis(ms)
    }

    /// Reset after successful connection.
    pub fn reset(&mut self) {
        self.current_ms = self.min_ms;
    }
}

impl Default for Backoff {
    fn default() -> Self {
        Self::new()
    }
}

/// Simple pseudo-random float in [0, 1) using system time as seed.
fn rand_jitter() -> f64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    (nanos % 1000) as f64 / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_backoff_increases() {
        let mut b = Backoff::new();
        let d1 = b.next().as_millis();
        let d2 = b.next().as_millis();
        // With jitter, d2 should generally be larger than d1
        // (not strictly guaranteed with jitter, but the base doubles)
        assert!(d1 >= 800); // 1000ms ± 20%
        assert!(d2 >= 1600); // 2000ms ± 20%
    }

    #[test]
    fn test_backoff_caps_at_max() {
        let mut b = Backoff::new();
        for _ in 0..20 {
            b.next();
        }
        let d = b.next().as_millis();
        assert!(d <= 36_000); // max 30s + 20% jitter
    }

    #[test]
    fn test_reset() {
        let mut b = Backoff::new();
        b.next(); b.next(); b.next();
        b.reset();
        let d = b.next().as_millis();
        assert!(d <= 1200); // back to ~1s
    }
}
