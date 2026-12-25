import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  CHANGES,
  answers,
  capacityStatus,
  chainLinks,
  checkReceipt,
  decision,
  depositBlock,
  headline,
  money,
  parseReceipt,
  type Capacity,
} from "../../apps/web/src/settlement.ts";

const fixture = (name: string) =>
  parseReceipt(JSON.parse(readFileSync(new URL(`../../spec/fixtures/public-settlement/${name}.json`, import.meta.url), "utf8")))!;
const recorded = fixture("recovered-rejection");
const change = (id: string) => checkReceipt(CHANGES.find(([c]) => c === id)![2](recorded), recorded.binding);

test("recorded rejection: delivered, not deposited, reclaimed, do not pay again", () => {
  assert.equal(headline(recorded), "Delivered 1.50 · Deposited 0 · Reclaimed 1.50 on Sepolia");
  assert.equal(decision(recorded), "Do not pay again. Review the invoice.");
  assert.equal(chainLinks(recorded).length, 5);
  assert.match(answers(recorded)[2]![1], /return to Stellar is a separate transfer/);
});

test("applied case is a confirmed deposit", () => {
  const applied = fixture("applied");
  assert.equal(decision(applied), "Deposit confirmed. Do not pay again.");
  assert.deepEqual(checkReceipt(applied, applied.binding).notes, []);
});

test("incomplete or contradictory evidence never suggests a retry or a resend", () => {
  for (const completeness of ["PENDING", "UNAVAILABLE", "AMBIGUOUS", "CONTRADICTORY"] as const) {
    const r = { ...recorded, nextAction: "BENEFICIARY_MAY_RETRY_OR_RECLAIM" as const, evidence: { ...recorded.evidence, completeness } };
    assert.doesNotMatch(decision(r), /retry|reclaim/i);
    assert.match(decision(r), /Do not resend/);
    assert.equal(answers(r)[3]![1], "No action is suggested while the evidence is incomplete.");
  }
});

test("a repeated log changes no total; every other change is flagged", () => {
  const repeat = change("repeat");
  assert.equal(repeat.receipt.evidence.completeness, "COMPLETE");
  assert.equal(headline(repeat.receipt), headline(recorded));
  assert.equal(chainLinks(repeat.receipt).length, 5);
  for (const id of ["beneficiary", "vault", "amount", "conflict"]) assert.equal(change(id).receipt.evidence.completeness, "CONTRADICTORY", id);
  assert.equal(change("missing").receipt.evidence.completeness, "UNAVAILABLE");
});

test("a body that is not a receipt is no evidence", () => {
  for (const body of [null, {}, { version: 2 }, { version: 1, evidence: { completeness: "COMPLETE" } }, { code: "DEPENDENCY_UNAVAILABLE" }]) {
    assert.equal(parseReceipt(body), null);
  }
  assert.ok(parseReceipt({ version: 1, evidence: { completeness: "UNSUPPORTED" } }));
  assert.equal(money(null, 6), "unknown");
  assert.equal(money("1500000", 6), "1.50");
});

test("capacity: cap - 1, cap, cap + 1, straddling and unread", () => {
  assert.equal(capacityStatus("1000000", "999999", "999999"), "FITS");
  assert.equal(capacityStatus("1000000", "1000000", "1000000"), "FITS");
  assert.equal(capacityStatus("1000000", "1000001", "1000001"), "EXCEEDS");
  assert.equal(capacityStatus("1000000", "999999", "1000001"), "UNCERTAIN");
  assert.equal(capacityStatus(null, "1", "1"), "UNCERTAIN");
  const at = (status: Capacity["status"]): Capacity => ({ cap: "1", netMin: "1", netMax: "1", status, observedAt: null });
  assert.equal(depositBlock("REFERENCE_DEPOSIT", at("FITS"), true), null);
  assert.match(depositBlock("REFERENCE_DEPOSIT", at("EXCEEDS"), true)!, /Nothing is signed/);
  assert.match(depositBlock("REFERENCE_DEPOSIT", at("UNCERTAIN"), true)!, /not confirmed/);
  assert.match(depositBlock("REFERENCE_DEPOSIT", undefined, true)!, /not confirmed/);
  assert.equal(depositBlock("REFERENCE_DEPOSIT", undefined, false), null);
  assert.equal(depositBlock("TRANSFER", undefined, true), null);
});
