use anyhow::{ensure, Context, Result};
use ort::{
    environment::Environment,
    session::Session,
    value::{TensorElementType, TensorRef},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

use super::{
    native::Frame,
    recognition::{self, FrameResult, Transform, COUNT},
};

#[derive(Deserialize)]
struct Model {
    file: String,
    sha256: String,
    #[serde(default)]
    labels_sha256: String,
}
#[derive(Deserialize)]
struct Models {
    pose6: Model,
    objects: Model,
}
#[derive(Deserialize)]
struct Manifest {
    schema_version: u32,
    models: Models,
}
#[derive(Deserialize)]
struct Label {
    id: usize,
    name: String,
    enabled: bool,
}

fn checked(path: &Path, digest: &str) -> Result<Vec<u8>> {
    let bytes = fs::read(path)?;
    ensure!(
        format!("{:x}", Sha256::digest(&bytes)) == digest,
        "webcam asset hash mismatch"
    );
    Ok(bytes)
}

fn load_session(
    env: &Environment,
    root: &Path,
    spec: &Model,
    name: &str,
    channels: i64,
) -> Result<Session> {
    ensure!(spec.file == name, "invalid model file");
    let bytes = checked(&root.join(name), &spec.sha256)?;
    let session = Session::builder(env)?
        .with_intra_threads(4)
        .map_err(|e| anyhow::anyhow!("{e}"))?
        .commit_from_memory(&bytes)?;
    let output = [1, channels, COUNT as i64];
    for (nodes, expected_name, dims) in [
        (session.inputs(), "images", &[1, 3, 640, 640][..]),
        (session.outputs(), "output0", &output[..]),
    ] {
        ensure!(
            nodes.len() == 1
                && nodes[0].name() == expected_name
                && nodes[0].dtype().tensor_type() == Some(TensorElementType::Float32)
                && nodes[0]
                    .dtype()
                    .tensor_shape()
                    .is_some_and(|s| &s[..] == dims),
            "invalid {name} {expected_name} contract"
        );
    }
    Ok(session)
}

pub struct Engine {
    pose: Session,
    objects: Session,
    labels: Vec<String>,
}

impl Engine {
    pub fn load(resources: &Path) -> Result<Self> {
        let root = resources.join("models");
        let spec: Manifest = serde_json::from_slice(&fs::read(root.join("model.json"))?)?;
        ensure!(spec.schema_version == 1);
        let labels: Vec<Label> = serde_json::from_slice(&checked(
            &root.join("objects.labels.json"),
            &spec.models.objects.labels_sha256,
        )?)?;
        ensure!(
            labels.len() == 80
                && labels
                    .iter()
                    .enumerate()
                    .all(|(i, l)| i == l.id && l.enabled == matches!(i, 0 | 63 | 67 | 73))
        );
        for (id, name) in [
            (0, "person"),
            (63, "laptop"),
            (67, "cell phone"),
            (73, "book"),
        ] {
            ensure!(labels[id].name == name);
        }
        let env = ort::init_from(resources.join("webcam/onnxruntime.dll"))?.build()?;
        Ok(Self {
            pose: load_session(&env, &root, &spec.models.pose6, "pose6.onnx", 17)?,
            objects: load_session(&env, &root, &spec.models.objects, "objects.onnx", 84)?,
            labels: labels.into_iter().map(|l| l.name).collect(),
        })
    }

    pub fn infer(&mut self, frame: &Frame) -> Result<FrameResult> {
        process(frame, &mut self.pose, &mut self.objects, &self.labels)
    }
}

// Decode within the lifetime of the session outputs, without copying raw tensors.
pub(super) trait Inference {
    fn run_decoded<T>(
        &mut self,
        input: &[f32],
        channels: usize,
        decode: impl FnOnce(&[f32]) -> Result<T>,
    ) -> Result<T>;
}

impl Inference for Session {
    fn run_decoded<T>(
        &mut self,
        input: &[f32],
        channels: usize,
        decode: impl FnOnce(&[f32]) -> Result<T>,
    ) -> Result<T> {
        let tensor = TensorRef::from_array_view(([1usize, 3, 640, 640], input))?;
        let outputs = self.run(ort::inputs!["images" => tensor])?;
        let (shape, raw) = outputs
            .get("output0")
            .context("missing output0")?
            .try_extract_tensor::<f32>()?;
        ensure!(shape[..] == [1, channels as i64, COUNT as i64]);
        decode(raw)
    }
}

pub(super) fn process(
    frame: &Frame,
    pose: &mut impl Inference,
    objects: &mut impl Inference,
    labels: &[String],
) -> Result<FrameResult> {
    let (w, h) = frame.size();
    let tr = Transform::new(w, h);
    let input = tr.input(frame, false)?;
    let first = pose.run_decoded(&input, 17, |raw| recognition::faces(raw, &tr, false))?;
    let flipped = pose.run_decoded(&tr.input(frame, true)?, 17, |raw| {
        recognition::faces(raw, &tr, true)
    })?;
    let found = objects.run_decoded(&input, 84, |raw| recognition::objects(raw, &tr, labels))?;
    Ok(recognition::combine(
        frame.id,
        &tr,
        first,
        flipped,
        Some(found),
    ))
}
