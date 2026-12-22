import { reserveSigningHash } from "../src/reserve.ts";
import test from "node:test";
import assert from "node:assert/strict";
import {
  bundleDigest,
  commitmentDigest,
  parseReceiptBundle,
  parseVerdict,
  verifyReceipt,
} from "../src/index.ts";

// Same bundle and digests as GOLDEN_* in tests/e07/E07-C.rs (Rust SDK).
const GOLDEN_BUNDLE_DIGEST = "0x295c5f23892ebe79cecab007023dea893273946e4f4ffc1ff6ffb793516e3746";
const GOLDEN_COMMITMENT_DIGEST = "0x0c79cf8db879f103ee80cf9ca1c5dd652ffb4ddee96eaeb02b1e24dd99dcb5e3";
const BUNDLE_JSON = "{\"version\":1,\"receipt\":{\"id\":\"00000000-0000-4000-8000-000000000777\",\"orgId\":\"00000000-0000-4000-8000-000000000001\",\"intentId\":\"00000000-0000-4000-8000-000000000777\",\"messageId\":\"0xabababababababababababababababababababababababababababababababab\",\"txId\":\"0x1111111111111111111111111111111111111111111111111111111111111111\",\"asset\":\"eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238\",\"actual\":\"995000\",\"fee\":\"5000\",\"beneficiary\":\"0x1212121212121212121212121212121212121212\",\"observedAt\":\"2026-12-18T12:00:40Z\"},\"commitment\":{\"obligationId\":\"00000000-0000-4000-8000-000000000001\",\"revision\":1,\"quoteId\":\"00000000-0000-4000-8000-000000000001\",\"deadline\":\"2026-12-18T12:15:00Z\",\"policyDigest\":\"0x1111111111111111111111111111111111111111111111111111111111111111\",\"feeCeiling\":\"10000\",\"legs\":[{\"position\":0,\"beneficiary\":\"0x1212121212121212121212121212121212121212\",\"payeeVersionId\":\"00000000-0000-4000-8000-000000000001\",\"minimum\":\"900000\"},{\"position\":1,\"beneficiary\":\"0x3434343434343434343434343434343434343434\",\"payeeVersionId\":\"00000000-0000-4000-8000-000000000001\",\"minimum\":\"1000\"}]},\"commitmentDigest\":\"0x0c79cf8db879f103ee80cf9ca1c5dd652ffb4ddee96eaeb02b1e24dd99dcb5e3\",\"finality\":\"FINAL\",\"ledgerActual\":\"995000\",\"events\":[\"SOURCE_TX\",\"DESTINATION_RECEIPT\",\"LEDGER_POST\"],\"manifestExpiresAt\":\"2026-12-19T00:00:00Z\",\"bundleDigest\":\"0x295c5f23892ebe79cecab007023dea893273946e4f4ffc1ff6ffb793516e3746\"}";

test("TS digests equal the Rust goldens", () => {
  const b = parseReceiptBundle(BUNDLE_JSON);
  assert.equal(commitmentDigest(b.commitment), GOLDEN_COMMITMENT_DIGEST);
  assert.equal(bundleDigest(b), GOLDEN_BUNDLE_DIGEST);
  assert.equal(b.commitmentDigest, GOLDEN_COMMITMENT_DIGEST);
  assert.equal(b.bundleDigest, GOLDEN_BUNDLE_DIGEST);
});

test("offline verify passes the golden bundle and flags tampering", () => {
  const b = parseReceiptBundle(BUNDLE_JSON);
  const ok = verifyReceipt(b, "2026-12-18T12:05:00Z");
  assert.equal(ok.integrityOk, true);
  assert.equal(ok.currentFinality, "NOT_ESTABLISHED");
  const t = parseReceiptBundle(BUNDLE_JSON);
  t.receipt.actual = "999000";
  t.ledgerActual = "999000";
  assert.deepEqual(verifyReceipt(t, "2026-12-18T12:05:00Z").findings.map((f) => f.code), ["BUNDLE_DIGEST_MISMATCH"]);
  const f = parseReceiptBundle(BUNDLE_JSON);
  f.commitment.legs.reverse();
  assert.ok(verifyReceipt(f, "2026-12-18T12:05:00Z").findings.some((x) => x.code === "COMMITMENT_MISMATCH"));
});

test("parseReceiptBundle rejects wrong version and unknown keys", () => {
  assert.throws(() => parseReceiptBundle(BUNDLE_JSON.replace('"version":1', '"version":2')));
  assert.throws(() => parseReceiptBundle(BUNDLE_JSON.replace('"version":1,', '"version":1,"x":1,')));
});

const hold = {
  rule: "FRESHNESS",
  observed: null,
  threshold: "300",
  observedAt: null,
  evidenceAgeSecs: null,
  nextStep: "Refresh balances.",
};
const verdict = (over: Record<string, unknown> = {}) => ({
  schema: 1,
  outcome: "HOLD",
  configDigest: "0xabc",
  evaluatedAt: "2026-12-18T12:00:00Z",
  holds: [hold],
  supersedes: null,
  ...over,
});

test("parseVerdict accepts a valid HOLD/ALLOW and keeps unknown (null) measurements", () => {
  const v = parseVerdict(verdict());
  assert.equal(v.outcome, "HOLD");
  assert.equal(v.holds[0].observed, null);
  assert.equal(parseVerdict(verdict({ outcome: "ALLOW", holds: [] })).outcome, "ALLOW");
  const nested = parseVerdict(verdict({ supersedes: verdict() }));
  assert.equal(nested.supersedes?.outcome, "HOLD");
});

test("parseVerdict rejects contradictions and malformed input", () => {
  assert.throws(() => parseVerdict(verdict({ outcome: "ALLOW" })), /contradicts/);
  assert.throws(() => parseVerdict(verdict({ outcome: "HOLD", holds: [] })), /contradicts/);
  assert.throws(() => parseVerdict(verdict({ schema: 2 })), /schema/);
  assert.throws(() => parseVerdict(verdict({ outcome: "MAYBE" })), /outcome/);
  assert.throws(() => parseVerdict(verdict({ holds: [{ ...hold, evidenceAgeSecs: -1 }] })), /evidenceAgeSecs/);
  assert.throws(() => parseVerdict(verdict({ holds: [{ ...hold, observed: 5 }] })), /observed/);
  assert.throws(() => parseVerdict(verdict({ supersedes: verdict({ outcome: "ALLOW" }) })), /contradicts/);
  assert.throws(() => parseVerdict(null));
});

test("reserveSigningHash signs only reserve on the expected contract and network", async () => {
  // CBLC... is 32 bytes of contract id; build the preimage around it.
  const contract = "CAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQC526";
  const make = (id: string, name: string) =>
    Buffer.from(
      "00000009" +
        "cee0302d59844d32bdca915c8203dd44b33fbb7edc19051ea37abedf28ecd472" +
        "0000000000000001" + "00000002" + "00000000" + "00000001" + id +
        "00000007" + Buffer.from(name).toString("hex") + "00" + "00000000" + "00000000",
      "hex",
    ).toString("base64");
  const hash = await reserveSigningHash(make("01".repeat(32), "reserve"), contract);
  assert.equal(hash.length, 32);
  await assert.rejects(reserveSigningHash(make("02".repeat(32), "reserve"), contract));
  await assert.rejects(reserveSigningHash(make("01".repeat(32), "reserva"), contract));
});
