use sha2::{Digest, Sha256};

use super::model::Event;

/// Canonical JSON serialization: sort object keys by UTF-8 byte order (recursive),
/// no extra whitespace, integers as decimal, strings with minimal escaping.
/// Must match the dashboard backend canonicalization and shared test vectors.
pub fn canonical_json(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "null".into(),
        serde_json::Value::Bool(b) => if *b { "true" } else { "false" }.into(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => serde_json::to_string(s).unwrap_or_default(),
        serde_json::Value::Array(arr) => {
            let items: Vec<String> = arr.iter().map(canonical_json).collect();
            format!("[{}]", items.join(","))
        }
        serde_json::Value::Object(map) => {
            let mut keys: Vec<&str> = map.keys().map(|k| k.as_str()).collect();
            keys.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
            let pairs: Vec<String> = keys
                .iter()
                .map(|k| {
                    let key_json = serde_json::to_string(k).unwrap_or_default();
                    let val_json = canonical_json(&map[*k]);
                    format!("{}:{}", key_json, val_json)
                })
                .collect();
            format!("{{{}}}", pairs.join(","))
        }
    }
}

/// Compute the hash for a single event.
/// input = prev_hash + "\n" + id + "\n" + session_id + "\n" + seq + "\n"
///         + type + "\n" + ts + "\n" + canonical(payload)
pub fn compute_hash(
    prev_hash: &str,
    id: &str,
    session_id: &str,
    seq: u64,
    event_type: &str,
    ts: u64,
    payload: &serde_json::Value,
) -> String {
    let canonical = canonical_json(payload);
    let input = format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n{}",
        prev_hash, id, session_id, seq, event_type, ts, canonical
    );
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    hex::encode(hasher.finalize())
}

/// Verify that an event's hash is correct.
pub fn verify_hash(event: &Event) -> bool {
    let expected = compute_hash(
        &event.prev_hash,
        &event.id,
        &event.session_id,
        event.seq,
        &event.event_type,
        event.ts,
        &event.payload,
    );
    expected == event.hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn load_test_vectors() -> Vec<serde_json::Value> {
        // Try loading from protocol/test-vectors/hash.json relative to workspace root
        let paths = [
            "../../protocol/test-vectors/hash.json",
            "../protocol/test-vectors/hash.json",
            "protocol/test-vectors/hash.json",
        ];
        for path in &paths {
            if let Ok(content) = std::fs::read_to_string(path) {
                if let Ok(vectors) = serde_json::from_str::<Vec<serde_json::Value>>(&content) {
                    return vectors;
                }
            }
        }
        vec![] // If file not found, skip test vectors
    }

    #[test]
    fn test_canonical_empty() {
        assert_eq!(canonical_json(&json!({})), "{}");
    }

    #[test]
    fn test_canonical_key_sorting() {
        // Keys must be sorted by UTF-8 byte order
        let v = json!({"z": 1, "a": 2, "m": 3});
        assert_eq!(canonical_json(&v), r#"{"a":2,"m":3,"z":1}"#);
    }

    #[test]
    fn test_canonical_nested_sorted() {
        let v = json!({"b": {"z": 1, "a": 2}, "a": 3});
        assert_eq!(canonical_json(&v), r#"{"a":3,"b":{"a":2,"z":1}}"#);
    }

    #[test]
    fn test_canonical_array_order_preserved() {
        let v = json!([3, 1, 2]);
        assert_eq!(canonical_json(&v), "[3,1,2]");
    }

    #[test]
    fn test_canonical_null() {
        assert_eq!(canonical_json(&json!(null)), "null");
    }

    #[test]
    fn test_canonical_bool() {
        assert_eq!(canonical_json(&json!(true)), "true");
        assert_eq!(canonical_json(&json!(false)), "false");
    }

    #[test]
    fn test_canonical_negative_number() {
        assert_eq!(canonical_json(&json!(-300000)), "-300000");
    }

    #[test]
    fn test_test_vectors() {
        let vectors = load_test_vectors();
        for v in &vectors {
            let canonical = canonical_json(&v["payload"]);
            let expected_canonical = v["expected_canonical"].as_str().unwrap_or("");
            assert_eq!(
                canonical, expected_canonical,
                "canonical mismatch for: {}",
                v["description"]
            );

            let hash = compute_hash(
                v["prev_hash"].as_str().unwrap_or(""),
                v["id"].as_str().unwrap_or(""),
                v["session_id"].as_str().unwrap_or(""),
                v["seq"].as_u64().unwrap_or(0),
                v["type"].as_str().unwrap_or(""),
                v["ts"].as_u64().unwrap_or(0),
                &v["payload"],
            );
            assert_eq!(
                hash,
                v["expected_hash"].as_str().unwrap_or(""),
                "hash mismatch for: {}",
                v["description"]
            );
        }
    }
}
