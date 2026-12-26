import test from "node:test";
import assert from "node:assert/strict";
import { recorded, summarize } from "./settlement.ts";

const drill = "4b79d7f91dd1eb18b3b10a351fb918367eed4052d22665c457f3984704920981";

test("recorded rejection: delivered, not deposited, reclaimed, do not pay again", () => {
  const out = summarize(recorded(drill));
  for (const line of ["yes, 1.500000 USDC", "REJECTED, 2 attempt(s), code 15, 15; deposited 0.000000 USDC", "BENEFICIARY", "DO_NOT_PAY_AGAIN_REVIEW"]) {
    assert.ok(out.includes(line), line);
  }
});

test("incomplete evidence never passes through a retry suggestion", () => {
  const r = recorded(drill);
  r.evidence.completeness = "CONTRADICTORY";
  r.nextAction = "BENEFICIARY_MAY_RETRY_OR_RECLAIM";
  assert.match(summarize(r), /next {6}REVIEW_EVIDENCE/);
});

test("an unrecorded hash is not substituted", () => {
  assert.throws(() => recorded("0".repeat(64)), /no recorded case/);
});

test("a failed burn reports that nothing left the source", () => {
  const r = recorded(drill);
  r.source.status = "FAILED";
  r.nextAction = "NONE";
  const out = summarize(r);
  assert.match(out, /arrived {3}no, the burn failed/);
  assert.match(out, /no USDC left the source/);
});
