import assert from "node:assert/strict";
import test from "node:test";
import { checkBundle } from "../src/ui/verify/check.ts";

// Golden bundle from packages/sdk/test/verify.test.ts.
const BUNDLE_JSON = "{\"version\":1,\"receipt\":{\"id\":\"00000000-0000-4000-8000-000000000777\",\"orgId\":\"00000000-0000-4000-8000-000000000001\",\"intentId\":\"00000000-0000-4000-8000-000000000777\",\"messageId\":\"0xabababababababababababababababababababababababababababababababab\",\"txId\":\"0x1111111111111111111111111111111111111111111111111111111111111111\",\"asset\":\"eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238\",\"actual\":\"995000\",\"fee\":\"5000\",\"beneficiary\":\"0x1212121212121212121212121212121212121212\",\"observedAt\":\"2026-12-18T12:00:40Z\"},\"commitment\":{\"obligationId\":\"00000000-0000-4000-8000-000000000001\",\"revision\":1,\"quoteId\":\"00000000-0000-4000-8000-000000000001\",\"deadline\":\"2026-12-18T12:15:00Z\",\"policyDigest\":\"0x1111111111111111111111111111111111111111111111111111111111111111\",\"feeCeiling\":\"10000\",\"legs\":[{\"position\":0,\"beneficiary\":\"0x1212121212121212121212121212121212121212\",\"payeeVersionId\":\"00000000-0000-4000-8000-000000000001\",\"minimum\":\"900000\"},{\"position\":1,\"beneficiary\":\"0x3434343434343434343434343434343434343434\",\"payeeVersionId\":\"00000000-0000-4000-8000-000000000001\",\"minimum\":\"1000\"}]},\"commitmentDigest\":\"0x0c79cf8db879f103ee80cf9ca1c5dd652ffb4ddee96eaeb02b1e24dd99dcb5e3\",\"finality\":\"FINAL\",\"ledgerActual\":\"995000\",\"events\":[\"SOURCE_TX\",\"DESTINATION_RECEIPT\",\"LEDGER_POST\"],\"manifestExpiresAt\":\"2026-12-19T00:00:00Z\",\"bundleDigest\":\"0x295c5f23892ebe79cecab007023dea893273946e4f4ffc1ff6ffb793516e3746\"}";
const now = new Date("2026-12-18T12:30:00.500Z");
const codes = (text, at = now) => checkBundle(text, at).report.findings.map((f) => f.code);

test("uploaded bundle: pass, tamper, stale, malformed", () => {
  assert.deepEqual(codes(BUNDLE_JSON), []);
  assert.ok(codes(BUNDLE_JSON.replace('"fee":"5000"', '"fee":"1"')).includes("BUNDLE_DIGEST_MISMATCH"));
  assert.deepEqual(codes(BUNDLE_JSON, new Date("2026-12-20T00:00:00Z")), ["MANIFEST_STALE"]);
  assert.equal(checkBundle("not json", now).kind, "INVALID");
  assert.equal(checkBundle("{}", now).kind, "INVALID");
  // The download is the parsed bundle: it still verifies, and unknown fields never get that far.
  assert.deepEqual(codes(JSON.stringify(checkBundle(BUNDLE_JSON, now).bundle)), []);
  assert.equal(checkBundle(BUNDLE_JSON.replace('"version":1,', '"version":1,"secret":"x",'), now).kind, "INVALID");
});
