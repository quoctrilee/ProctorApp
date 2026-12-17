use crate::events::model::{EventSource, RawEvent, Severity};
use crate::monitors::EventSender;
use serde::Serialize;
use serde_json::json;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

// Yaw and pitch in degrees, horizontal and vertical nose offsets in percentage points.
type Sample = [Option<f64>; 4];
const WINDOW: Duration = Duration::from_secs(3);

#[derive(Default, Serialize)]
pub(super) struct Reading {
    yaw: Option<f64>,
    pitch: Option<f64>,
    pub(super) hint: Option<&'static str>,
}

#[derive(Default)]
pub(super) struct Monitor {
    baseline: Option<Sample>,
    samples: Vec<(Instant, Sample)>,
    previous: Option<Instant>,
    smooth: Sample,
    window: VecDeque<(Instant, Option<&'static str>)>,
    level: Duration,
    sent: bool,
}

fn direction([yaw, pitch, x, y]: Sample) -> Option<(&'static str, &'static str, &'static str)> {
    let [yaw, pitch, x, y] = [yaw, pitch, x, y].map(Option::unwrap_or_default);
    let side = if x.abs() >= 15. {
        x
    } else if yaw.abs() >= 24. {
        yaw
    } else {
        0.
    };
    if side < 0. {
        Some(("webcam_head_turn", "left", "head_left"))
    } else if side > 0. {
        Some(("webcam_head_turn", "right", "head_right"))
    } else if pitch <= -35. || (pitch < 25. && y <= -12.) {
        Some(("webcam_head_down", "down", "head_down"))
    } else if pitch >= 25. || y >= 12. {
        Some(("webcam_head_up", "up", "head_up"))
    } else {
        None
    }
}

impl Monitor {
    pub(super) fn interrupt(&mut self) {
        *self = Self {
            baseline: self.baseline,
            ..Self::default()
        };
    }

    fn calibrate(&mut self, now: Instant, sample: Sample) {
        if sample[..2].iter().any(|a| a.is_none_or(|v| v.abs() > 30.))
            || sample[2].is_some_and(|v| v.abs() > 12.)
        {
            self.samples.clear();
            return;
        }
        if self
            .samples
            .iter()
            .any(|(_, old)| (0..2).any(|i| (old[i].unwrap() - sample[i].unwrap()).abs() > 10.))
        {
            self.samples.clear();
        }
        self.samples.push((now, sample));
        if self.samples.len() < 6 || now - self.samples[0].0 < Duration::from_millis(1500) {
            return;
        }
        self.baseline = Some(std::array::from_fn(|i| {
            let mut values: Vec<_> = self.samples.iter().filter_map(|(_, s)| s[i]).collect();
            if values.len() < 4 {
                return None;
            }
            values.sort_by(f64::total_cmp);
            let n = values.len();
            Some((values[(n - 1) / 2] + values[n / 2]) / 2.)
        }));
        self.samples.clear();
    }

    pub(super) fn observe(&mut self, now: Instant, sample: Sample, bus: &EventSender) -> Reading {
        let sample = sample.map(|v| v.filter(|x| x.is_finite()));
        if self
            .previous
            .is_some_and(|t| now - t > Duration::from_millis(750))
        {
            self.interrupt();
        }
        if sample.iter().all(Option::is_none) {
            self.interrupt();
            return Reading {
                hint: Some("pose_unavailable"),
                ..Default::default()
            };
        }
        let dt = self
            .previous
            .replace(now)
            .map_or(Duration::ZERO, |t| now - t);
        if self.baseline.is_none() {
            self.calibrate(now, sample);
        }
        let Some(base) = self.baseline else {
            return Reading {
                hint: Some("calibrating"),
                ..Default::default()
            };
        };
        let delta: Sample = std::array::from_fn(|i| {
            let alpha = if i < 2 { 0.3 } else { 0.5 };
            self.smooth[i] =
                sample[i].map(|v| self.smooth[i].map_or(v, |last| alpha * v + (1. - alpha) * last));
            self.smooth[i].zip(base[i]).map(|(v, b)| v - b)
        });
        let detected = direction(delta);
        if detected.is_none() && delta[0].is_none() {
            self.interrupt();
            return Reading {
                hint: Some("pose_unavailable"),
                ..Default::default()
            };
        }
        self.window.push_back((now, detected.map(|d| d.0)));
        while self.window.len() > 1 && now - self.window[1].0 >= WINDOW {
            self.window.pop_front();
        }
        let [yaw, pitch, _, _] = delta;
        if let Some((rule, dir, _)) = detected {
            self.level = (self.level + dt).min(WINDOW);
            let span = now - self.window[0].0;
            let frames = self.window.len();
            if !self.sent && self.level >= WINDOW && span >= WINDOW && frames >= 3 {
                let hits = self.window.iter().filter(|(_, r)| *r == Some(rule)).count();
                if hits * 10 >= frames * 7 {
                    // Whole units keep Rust and JS event hashes identical (e.g. 25 vs 25.0).
                    let [yaw, pitch, shift, lift] = delta.map(|v| v.map(|x| x.round() as i64));
                    self.sent = bus
                        .try_send(RawEvent::new(
                            "WEBCAM_DETECTED",
                            EventSource::App,
                            Severity::Warning,
                            json!({
                                "rule": rule, "direction": dir, "yaw": yaw, "pitch": pitch,
                                "nose_offset": shift, "vertical_offset": lift,
                                "hits": hits, "frames": frames, "duration_ms": span.as_millis() as u64
                            }),
                            None,
                        ))
                        .is_ok();
                }
            }
        } else {
            self.level = self.level.saturating_sub(dt.mul_f64(1.2));
            if self.level.is_zero() {
                self.sent = false;
            }
        }
        Reading {
            yaw,
            pitch,
            hint: detected.map(|d| d.2),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(yaw: f64, pitch: f64) -> Sample {
        [Some(yaw), Some(pitch), Some(5.), Some(-50.)]
    }

    #[test]
    fn limits_and_fallbacks() {
        for (values, hint) in [
            ([Some(-24.), None, None, None], "head_left"),
            ([Some(24.), None, None, None], "head_right"),
            ([None, Some(-35.), None, None], "head_down"),
            ([None, Some(25.), None, None], "head_up"),
            ([None, None, Some(-15.), None], "head_left"),
            ([None, None, Some(15.), None], "head_right"),
            ([None, None, None, Some(-12.)], "head_down"),
            ([None, None, None, Some(12.)], "head_up"),
        ] {
            assert_eq!(direction(values).unwrap().2, hint);
        }
        assert!(direction([Some(23.9), Some(-34.9), Some(14.9), Some(11.9)]).is_none());
    }

    #[test]
    fn calibration_and_one_event_per_episode() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(16);
        let mut monitor = Monitor::default();
        let start = Instant::now();
        let mut frame = |i: u64, s| monitor.observe(start + Duration::from_millis(i * 100), s, &tx);
        for i in 0..20 {
            assert_eq!(frame(i, sample(40., 0.)).hint, Some("calibrating"));
        }
        for i in 20..35 {
            assert_eq!(frame(i, sample(8., 2.)).hint, Some("calibrating"));
        }
        assert_eq!(frame(35, sample(8., 2.)).yaw, Some(0.));
        for i in 36..65 {
            frame(i, sample(-32., 2.));
        }
        assert!(rx.try_recv().is_err());
        for i in 65..130 {
            frame(i, sample(-32., 2.));
        }
        let event = rx.try_recv().unwrap();
        assert_eq!(event.payload["rule"], "webcam_head_turn");
        assert_eq!(event.payload["direction"], "left");
        assert!(event.payload["yaw"].is_i64());
        assert_eq!(event.payload["pitch"], 0);
        assert_eq!(event.payload["duration_ms"], 3000);
        assert!(rx.try_recv().is_err());
        for i in 130..170 {
            frame(i, sample(8., 2.));
        }
        for i in 170..195 {
            frame(i, sample(8., 45.));
        }
        frame(195, [None; 4]);
        for i in 196..220 {
            frame(i, sample(8., 45.));
        }
        assert!(rx.try_recv().is_err());
        for i in 230..255 {
            frame(i, sample(8., 45.));
        }
        assert!(rx.try_recv().is_err());
        for i in 255..270 {
            frame(i, sample(8., 45.));
        }
        assert_eq!(rx.try_recv().unwrap().payload["rule"], "webcam_head_up");
        assert!(rx.try_recv().is_err());
    }
}
