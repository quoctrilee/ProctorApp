use anyhow::{ensure, Context, Result};
use ort::{session::Session, value::Tensor};

const WINDOW: usize = 512;
const CONTEXT: usize = 64;

pub struct SileroVAD {
    session: Session,
    state: Vec<f32>,
    context: [f32; CONTEXT],
}

impl SileroVAD {
    pub fn load() -> Result<Self> {
        let exe = std::env::current_exe()?;
        let dir = exe.parent().context("Missing executable directory")?;
        #[cfg(test)]
        let dir = dir
            .ancestors()
            .find(|p| p.ends_with("debug") || p.ends_with("release"))
            .unwrap();
        let resources = dir.join("resources");
        let env = crate::monitors::onnx_environment(&resources)?;
        let session = Session::builder(&env)?
            .with_intra_threads(1)
            .map_err(|e| anyhow::anyhow!("{e}"))?
            .commit_from_file(resources.join("models/silero_vad.onnx"))?;
        Ok(Self {
            session,
            state: vec![0.; 256],
            context: [0.; CONTEXT],
        })
    }

    pub fn process_chunk(&mut self, samples: &[f32]) -> Result<f32> {
        ensure!(samples.len() == WINDOW);
        // Silero v5 uses the previous 64 samples and a combined LSTM state.
        let input = [self.context.as_slice(), samples].concat();
        let outputs = self.session.run(ort::inputs! {
            "input" => Tensor::<f32>::from_array(([1, WINDOW + CONTEXT], input))?,
            "sr" => Tensor::<i64>::from_array(([0usize; 0], vec![16000i64]))?,
            "state" => Tensor::<f32>::from_array(([2, 1, 128], self.state.clone()))?,
        })?;
        let (_, values) = outputs
            .get("output")
            .context("Missing probability")?
            .try_extract_tensor::<f32>()?;
        let (_, state) = outputs
            .get("stateN")
            .context("Missing state")?
            .try_extract_tensor::<f32>()?;
        ensure!(
            state.len() == self.state.len()
                && values.len() == 1
                && (0.0..=1.0).contains(&values[0])
        );
        self.state.copy_from_slice(state);
        self.context.copy_from_slice(&samples[WINDOW - CONTEXT..]);
        Ok(values[0])
    }
}

#[test]
fn bundled_audio_model_handles_preflight_retry_and_exam_start() {
    // Each preflight probe drops its session before the next one starts.
    for _ in 0..3 {
        let mut vad = SileroVAD::load().unwrap();
        assert!(vad.process_chunk(&[0.; WINDOW]).unwrap() < 0.5);
    }
    let mut vad = SileroVAD::load().unwrap();
    for _ in 0..3 {
        assert!(vad.process_chunk(&[0.; WINDOW]).unwrap() < 0.5);
    }
}
