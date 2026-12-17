use crate::events::model::{EventSource, RawEvent, Severity};
use crate::monitors::EventSender;
use serde_json::json;
use std::{collections::VecDeque, time::Instant};

const RULES: [&str; 5] = [
    "webcam_phone",
    "webcam_multi_person",
    "webcam_laptop",
    "webcam_book",
    "webcam_no_person",
];

#[derive(Default)]
pub(super) struct Signals {
    pub(super) head: super::head::Monitor,
    frames: VecDeque<(Instant, [bool; 5])>,
    active: [bool; 5],
    absent_since: Option<Instant>,
    lost: bool,
}

impl Signals {
    pub fn lost(&mut self, bus: &EventSender) {
        if !self.lost {
            self.head.interrupt();
            self.lost = true;
            self.frames.clear();
            self.absent_since = None;
            let _ = bus.try_send(RawEvent::new(
                "WEBCAM_SIGNAL_LOST",
                EventSource::App,
                Severity::Warning,
                json!({}),
                None,
            ));
        }
    }

    pub fn observe(&mut self, now: Instant, flags: [bool; 5], bus: &EventSender) {
        if self.lost {
            self.lost = false;
            let _ = bus.try_send(RawEvent::new(
                "WEBCAM_SIGNAL_RESTORED",
                EventSource::App,
                Severity::Info,
                json!({}),
                None,
            ));
        }
        if flags[4] {
            self.absent_since.get_or_insert(now);
        } else {
            self.absent_since = None;
        }
        self.frames.push_back((now, flags));
        // Retain one sample at or immediately before the window boundary.
        while self.frames.len() > 1 && now.duration_since(self.frames[1].0).as_millis() >= 3000 {
            self.frames.pop_front();
        }
        let span = now.duration_since(self.frames[0].0).as_millis();
        let frames = self.frames.len();
        if span < 3000 || frames < 3 {
            return;
        }
        for (i, rule) in RULES.iter().enumerate() {
            let hits = self.frames.iter().filter(|(_, flags)| flags[i]).count();
            let duration = if i == 4 {
                self.absent_since
                    .map_or(0, |start| now.duration_since(start).as_millis())
            } else {
                span
            };
            let detected = if i == 4 {
                duration > 3000
            } else {
                hits * 10 >= frames * 7
            };
            if detected && !self.active[i] {
                self.active[i] = bus.try_send(RawEvent::new(
                    "WEBCAM_DETECTED", EventSource::App, Severity::Warning,
                    json!({"rule":rule, "hits":hits, "frames":frames, "duration_ms":duration as u64}),
                    None,
                )).is_ok();
            } else if hits == 0 {
                self.active[i] = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn sustained_phone_emits_once_and_recovers_after_absence() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(16);
        let mut signals = Signals::default();
        let start = Instant::now();
        for i in 0..=320 {
            signals.observe(
                start + Duration::from_secs(i),
                [!(301..310).contains(&i), false, false, false, false],
                &tx,
            );
            if i < 3 {
                assert!(rx.try_recv().is_err());
            }
        }
        assert_eq!(rx.try_recv().unwrap().payload["rule"], "webcam_phone");
        assert_eq!(rx.try_recv().unwrap().payload["rule"], "webcam_phone");
        assert!(rx.try_recv().is_err());
    }
}
