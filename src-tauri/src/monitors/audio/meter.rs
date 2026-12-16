use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, serde::Serialize, Debug, PartialEq)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum AudioStatus {
    Starting,
    Unavailable,
    Live {
        dbfs: i32,
        probability: f32,
        speech: bool,
    },
}

/// Only a recent measurement is shared with local UI windows, never samples.
pub struct Meter(Mutex<(Instant, AudioStatus)>);

impl Default for Meter {
    fn default() -> Self {
        Self(Mutex::new((Instant::now(), AudioStatus::Starting)))
    }
}

impl Meter {
    pub(super) fn update(&self, samples: &[f32], probability: f32, speech: bool) {
        let power = samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32;
        let dbfs = (10.0 * power.max(1e-9).log10()).round().min(0.) as i32;
        *self.0.lock().unwrap() = (
            Instant::now(),
            AudioStatus::Live {
                dbfs,
                probability,
                speech,
            },
        );
    }

    pub(super) fn fail(&self) {
        self.0.lock().unwrap().1 = AudioStatus::Unavailable;
    }

    pub fn status(&self) -> AudioStatus {
        let (at, status) = *self.0.lock().unwrap();
        if at.elapsed() > Duration::from_secs(3) {
            AudioStatus::Unavailable
        } else {
            status
        }
    }
}

#[test]
fn audio_meter_distinguishes_silence_speech_and_lost_input() {
    let meter = Meter::default();
    assert_eq!(meter.status(), AudioStatus::Starting);
    meter.update(&[0.; 512], 0., false);
    assert_eq!(
        meter.status(),
        AudioStatus::Live {
            dbfs: -90,
            probability: 0.,
            speech: false
        }
    );
    meter.update(&[0.5, -0.5], 0.8, true);
    assert_eq!(
        meter.status(),
        AudioStatus::Live {
            dbfs: -6,
            probability: 0.8,
            speech: true
        }
    );
    meter.0.lock().unwrap().0 -= Duration::from_secs(4);
    assert_eq!(meter.status(), AudioStatus::Unavailable);
    meter.update(&[1.], 0., false);
    meter.fail();
    assert_eq!(meter.status(), AudioStatus::Unavailable);
}
