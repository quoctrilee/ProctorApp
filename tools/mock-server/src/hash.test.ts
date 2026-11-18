import { describe, it, expect } from "vitest";
import { canonicalize, computeHash, verifyHash } from "../src/hash.js";
import { readFileSync } from "fs";
import { fileURLToPath } from "url";
import path from "path";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const vectorsPath = path.join(__dirname, "../../../protocol/test-vectors/hash.json");

interface TestVector {
  description: string;
  prev_hash: string;
  id: string;
  session_id: string;
  seq: number;
  type: string;
  ts: number;
  payload: Record<string, unknown>;
  expected_canonical: string;
  expected_hash: string;
}

const vectors: TestVector[] = JSON.parse(readFileSync(vectorsPath, "utf8"));

describe("Hash chain", () => {
  describe("canonicalize", () => {
    it("empty object", () => {
      expect(canonicalize({})).toBe("{}");
    });

    it("sorts keys ascending", () => {
      expect(canonicalize({ z: 1, a: 2, m: 3 })).toBe('{"a":2,"m":3,"z":1}');
    });

    it("nested objects have sorted keys recursively", () => {
      expect(canonicalize({ b: { z: 1, a: 2 }, a: 3 })).toBe('{"a":3,"b":{"a":2,"z":1}}');
    });

    it("arrays preserve order", () => {
      expect(canonicalize([3, 1, 2])).toBe("[3,1,2]");
    });

    it("null", () => {
      expect(canonicalize(null)).toBe("null");
    });

    it("booleans", () => {
      expect(canonicalize(true)).toBe("true");
      expect(canonicalize(false)).toBe("false");
    });

    it("negative numbers", () => {
      expect(canonicalize(-300000)).toBe("-300000");
    });

    it("strings are JSON-escaped", () => {
      expect(canonicalize('hello "world"')).toBe('"hello \\"world\\""');
    });
  });

  describe("test vectors", () => {
    for (const v of vectors) {
      it(v.description, () => {
        // Canonical
        expect(canonicalize(v.payload)).toBe(v.expected_canonical);

        // Hash
        const hash = computeHash({
          prevHash: v.prev_hash,
          id: v.id,
          sessionId: v.session_id,
          seq: v.seq,
          eventType: v.type,
          ts: v.ts,
          payload: v.payload,
        });
        expect(hash).toBe(v.expected_hash);

        // Verify
        expect(
          verifyHash({
            id: v.id,
            session_id: v.session_id,
            seq: v.seq,
            type: v.type,
            ts: v.ts,
            payload: v.payload,
            prev_hash: v.prev_hash,
            hash: v.expected_hash,
          })
        ).toBe(true);
      });
    }
  });

  it("wrong hash fails verification", () => {
    const v = vectors[0];
    expect(
      verifyHash({
        id: v.id,
        session_id: v.session_id,
        seq: v.seq,
        type: v.type,
        ts: v.ts,
        payload: v.payload,
        prev_hash: v.prev_hash,
        hash: "0".repeat(64), // wrong hash
      })
    ).toBe(false);
  });
});
