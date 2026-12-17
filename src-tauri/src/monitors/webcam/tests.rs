use super::*;
use recognition::{Transform, COUNT};
use serde_json::{json, Value};
use std::{fs, path::Path};

#[test]
fn bundled_runtime_supports_webcam_and_audio_together() {
    let exe = std::env::current_exe().unwrap();
    let assets = exe
        .ancestors()
        .find(|p| p.ends_with("debug") || p.ends_with("release"))
        .unwrap()
        .join("resources");
    let _webcam = Engine::load(&assets).unwrap();
    let mut audio = crate::monitors::audio::vad::SileroVAD::load().unwrap();
    assert!(audio.process_chunk(&[0.; 512]).unwrap() < 0.5);
}

#[test]
fn one_frame_shares_main_tensor_and_has_an_independent_flip() {
    #[derive(Default)]
    struct Stub(Vec<(usize, usize, f32, f32)>);
    impl runtime::Inference for Stub {
        fn run_decoded<T>(
            &mut self,
            input: &[f32],
            channels: usize,
            decode: impl FnOnce(&[f32]) -> anyhow::Result<T>,
        ) -> anyhow::Result<T> {
            assert_eq!(input.len(), 3 * 640 * 640);
            assert!((input[0] - 114. / 255.).abs() < 1e-6);
            let row = 160 * 640;
            self.0.push((
                input.as_ptr() as usize,
                channels,
                input[row],
                input[2 * 640 * 640 + row],
            ));
            decode(&vec![0.; channels * COUNT])
        }
    }
    let frame = Frame::sample(2, 1, vec![255, 0, 0, 0, 0, 255]);
    let (mut pose, mut objects) = (Stub::default(), Stub::default());
    let output = runtime::process(&frame, &mut pose, &mut objects, &[]).unwrap();
    assert_eq!(output.frame_id, 42);
    assert_eq!(pose.0.len(), 2);
    let p = pose.0[0].0;
    assert_eq!(pose.0[0], (p, 17, 1., 0.));
    assert_ne!(pose.0[1].0, p);
    assert_eq!(pose.0[1], (pose.0[1].0, 17, 0., 1.));
    assert_eq!(objects.0, vec![(p, 84, 1., 0.)]);
    assert_eq!(&frame.jpeg().unwrap()[..2], &[0xff, 0xd8]);
}

// The fixtures are little-endian, contiguous float32 .npy v1 files.
fn raw(path: &Path, channels: usize) -> Vec<f32> {
    let bytes = fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"\x93NUMPY\x01\x00");
    let header_size = u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
    let data = &bytes[10 + header_size..];
    assert_eq!(data.len(), 4 * channels * COUNT);
    data.chunks_exact(4)
        .map(|v| f32::from_le_bytes(v.try_into().unwrap()))
        .collect()
}

fn compare(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{path}");
            for (x, y) in a.iter().zip(b) {
                compare(x, y, path);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(a.len(), b.len());
            for (key, x) in a {
                compare(x, &b[key], key);
            }
        }
        (Value::Number(a), Value::Number(b)) => {
            let tolerance = match path {
                "yaw" | "pitch" | "nose_offset" | "vertical_offset" => 0.5,
                "rect" | "kpts" | "score" => 0.0001,
                _ => 0.,
            };
            assert!(
                (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() <= tolerance,
                "{path}: {a} != {b}"
            );
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

#[test]
fn decode_stored_outputs_against_reference_without_running_models() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("models/golden_test");
    let cases: Vec<Value> =
        serde_json::from_slice(&fs::read(root.join("expected_results.json")).unwrap()).unwrap();
    assert_eq!(cases.len(), 8);
    for case in cases {
        let expected = &case["result"];
        let tr = Transform::new(
            expected["width"].as_i64().unwrap() as i32,
            expected["height"].as_i64().unwrap() as i32,
        );
        let read = |key: &str, n| raw(&root.join(case["raw"][key].as_str().unwrap()), n);
        let first = recognition::faces(&read("pose6", 17), &tr, false).unwrap();
        let other = recognition::faces(&read("pose6_flip", 17), &tr, true).unwrap();
        let objects = recognition::objects(&read("objects", 84), &tr, &["person".into()]).unwrap();
        let result = recognition::combine(
            expected["frame_id"].as_u64().unwrap(),
            &tr,
            first,
            other,
            Some(objects),
        );
        compare(expected, &json!(result), "frame");
    }
}

#[test]
fn class_filter_uses_all_80_channels_and_skip_is_distinct_from_empty() {
    let tr = Transform::new(640, 480);
    let mut raw = vec![0.; 84 * COUNT];
    let labels: Vec<_> = (0..80).map(|i| i.to_string()).collect();
    for (c, v) in [(0, 320.), (1, 320.), (2, 100.), (3, 100.), (71, 0.2)] {
        raw[c * COUNT] = v;
    }
    let obj = recognition::objects(&raw, &tr, &labels).unwrap();
    assert_eq!(json!(obj)[0]["class_id"], 67);
    raw[5 * COUNT] = 0.9;
    assert!(recognition::objects(&raw, &tr, &labels).unwrap().is_empty());
    let skipped = recognition::combine(0, &tr, vec![], vec![], None);
    assert_eq!(json!(skipped)["objects_scanned"], false);
    assert!(recognition::faces(&raw, &tr, false).is_err());
}

#[test]
fn preview_keeps_only_latest_and_discards_in_flight_packets_after_hide() {
    let feed = Feed::new();
    let frame = |id| recognition::combine(id, &Transform::new(640, 480), vec![], vec![], None);
    feed.publish(frame(1), Some(String::new()), 0, Default::default());
    feed.publish(frame(2), Some(String::new()), 0, Default::default());
    assert_eq!(feed.take().unwrap().unwrap().result.frame_id, 2);
    assert!(feed.take().unwrap().is_none());
    feed.show(false);
    feed.publish(frame(3), None, 1, Default::default());
    assert_eq!(feed.status().hint, Some("no_face"));
    feed.show(true);
    feed.publish(frame(4), Some(String::new()), 0, Default::default());
    assert!(feed.take().unwrap().is_none());
    feed.fail("camera");
    assert_eq!(feed.status().hint, Some("camera"));
    assert!(feed.take().is_err());
    feed.publish(frame(5), Some(String::new()), 2, Default::default());
    assert_eq!(feed.status().hint, Some("no_face"));
    assert_eq!(feed.take().unwrap().unwrap().result.frame_id, 5);
}

#[test]
fn webcam_frame_command_is_exclusive_to_the_local_preview() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities");
    let mut grants = 0;
    for file in fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        if !path.extension().is_some_and(|ext| ext == "json") {
            continue;
        }
        let cap: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        if cap["permissions"]
            .as_array()
            .unwrap()
            .contains(&json!("allow-webcam-next"))
        {
            grants += 1;
            assert_eq!(cap["webviews"], json!(["webcam-preview"]));
            assert!(cap.get("windows").is_none() && cap.get("remote").is_none());
        }
    }
    assert_eq!(grants, 1);
}

#[test]
fn webcam_is_on_for_normal_exam_policies_and_honors_explicit_opt_out() {
    use crate::session::policy::Policy;
    assert!(Policy::from_json(&json!({})).webcam_enabled);
    assert!(Policy::from_json(&json!({"allowed_origins":["https://exam.test"]})).webcam_enabled);
    assert!(Policy::from_json(&json!({"navigation":{}})).webcam_enabled);
    assert!(!Policy::from_json(&json!({"webcam_enabled":false})).webcam_enabled);
    assert!(!Policy::from_json(&json!({"webcam":{"enabled":false}})).webcam_enabled);
    assert!(!Policy::from_json(&json!({"webcam":false})).webcam_enabled);
    assert!(!Policy::from_json(&json!({"webcam":{"enabled":"true"}})).webcam_enabled);
    assert!(Policy::from_json(&json!({"webcam":{"enabled":true}})).webcam_enabled);
    assert!(Policy::from_json(&json!({"navigation":{},"webcam":{"enabled":true}})).webcam_enabled);
}
