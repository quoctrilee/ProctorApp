/**
 * Generate test vector hashes - run once to populate hash.json
 * Usage: node --input-type=module < gen-vectors.mjs
 */
import { createHash } from "crypto";

function canonicalize(value) {
  if (value === null) return "null";
  if (typeof value === "boolean") return value ? "true" : "false";
  if (typeof value === "number") return String(value);
  if (typeof value === "string") return JSON.stringify(value);
  if (Array.isArray(value)) return "[" + value.map(canonicalize).join(",") + "]";
  if (typeof value === "object") {
    const keys = Object.keys(value).sort();
    return "{" + keys.map(k => JSON.stringify(k) + ":" + canonicalize(value[k])).join(",") + "}";
  }
  throw new Error("Unsupported type");
}

function computeHash({ prevHash, id, sessionId, seq, eventType, ts, payload }) {
  const input = [prevHash, id, sessionId, String(seq), eventType, String(ts), canonicalize(payload)].join("\n");
  return createHash("sha256").update(input, "utf8").digest("hex");
}

const vectors = [
  { description: "Empty payload", prev_hash: "0".repeat(64), id: "0192f0c4-0000-7000-8000-000000000001", session_id: "0192f0c4-0000-7000-8000-000000000002", seq: 1, type: "SESSION_STARTED", ts: 1760000000000, payload: {} },
  { description: "Nested payload with key sorting", prev_hash: "0".repeat(64), id: "0192f0c4-0000-7000-8000-000000000003", session_id: "0192f0c4-0000-7000-8000-000000000002", seq: 2, type: "FOCUS_LOST", ts: 1760000001000, payload: {"to": {"pid": 1234, "process": "notepad.exe", "title": "Untitled"}} },
  { description: "Negative numbers", prev_hash: "0".repeat(64), id: "0192f0c4-0000-7000-8000-000000000004", session_id: "0192f0c4-0000-7000-8000-000000000002", seq: 3, type: "SYSTEM_TIME_CHANGED", ts: 1760000002000, payload: {"delta_ms": -300000} },
  { description: "Unicode Vietnamese text", prev_hash: "0".repeat(64), id: "0192f0c4-0000-7000-8000-000000000005", session_id: "0192f0c4-0000-7000-8000-000000000002", seq: 4, type: "FOCUS_LOST", ts: 1760000003000, payload: {"to": {"process": "chrome.exe", "title": "Học phần Cấu trúc Dữ liệu – Học kỳ I"}} },
  { description: "Special characters requiring JSON escape", prev_hash: "0".repeat(64), id: "0192f0c4-0000-7000-8000-000000000006", session_id: "0192f0c4-0000-7000-8000-000000000002", seq: 5, type: "PAGE_NAVIGATED", ts: 1760000004000, payload: {"href": "http://example.com/path?q=a&b=c#frag"} },
  { description: "Reversed key order (must be sorted in canonical)", prev_hash: "0".repeat(64), id: "0192f0c4-0000-7000-8000-000000000007", session_id: "0192f0c4-0000-7000-8000-000000000002", seq: 6, type: "USB_DEVICE_ATTACHED", ts: 1760000005000, payload: {"vid": "0x1234", "pid": "0x5678", "name": "USB Drive", "class": "mass_storage"} },
];

const result = vectors.map(v => {
  const hash = computeHash({ prevHash: v.prev_hash, id: v.id, sessionId: v.session_id, seq: v.seq, eventType: v.type, ts: v.ts, payload: v.payload });
  const canonical = canonicalize(v.payload);
  return { ...v, expected_canonical: canonical, expected_hash: hash };
});

console.log(JSON.stringify(result, null, 2));
