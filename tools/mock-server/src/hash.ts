/**
 * Hash chain implementation (matches Rust events/hash.rs exactly).
 * Used for verifying event integrity.
 *
 * Algorithm:
 *   canonical(payload) = JSON with keys sorted ascending (recursive), no extra whitespace
 *   input = prev_hash + "\n" + id + "\n" + session_id + "\n" + seq + "\n" + type + "\n" + ts + "\n" + canonical(payload)
 *   hash  = hex_lowercase(SHA-256(input))
 */

import { createHash } from "crypto";

/** Canonicalize a JSON value: sort object keys recursively, no extra whitespace */
export function canonicalize(value: unknown): string {
  if (value === null) return "null";
  if (typeof value === "boolean") return value ? "true" : "false";
  if (typeof value === "number") {
    if (!Number.isFinite(value)) throw new Error("Non-finite number in payload");
    return String(value);
  }
  if (typeof value === "string") {
    return JSON.stringify(value);
  }
  if (Array.isArray(value)) {
    return "[" + value.map(canonicalize).join(",") + "]";
  }
  if (typeof value === "object") {
    const obj = value as Record<string, unknown>;
    const keys = Object.keys(obj).sort(); // byte-order ascending (UTF-8)
    return "{" + keys.map((k) => JSON.stringify(k) + ":" + canonicalize(obj[k])).join(",") + "}";
  }
  throw new Error(`Unsupported value type: ${typeof value}`);
}

/** Compute the hash for a single event */
export function computeHash(params: {
  prevHash: string;
  id: string;
  sessionId: string;
  seq: number;
  eventType: string;
  ts: number;
  payload: unknown;
}): string {
  const { prevHash, id, sessionId, seq, eventType, ts, payload } = params;
  const input = [
    prevHash,
    id,
    sessionId,
    String(seq),
    eventType,
    String(ts),
    canonicalize(payload),
  ].join("\n");
  return createHash("sha256").update(input, "utf8").digest("hex");
}

/** Verify that an event's hash is correct */
export function verifyHash(event: {
  id: string;
  session_id: string;
  seq: number;
  type: string;
  ts: number;
  payload: unknown;
  prev_hash: string;
  hash: string;
}): boolean {
  const expected = computeHash({
    prevHash: event.prev_hash,
    id: event.id,
    sessionId: event.session_id,
    seq: event.seq,
    eventType: event.type,
    ts: event.ts,
    payload: event.payload,
  });
  return expected === event.hash;
}
