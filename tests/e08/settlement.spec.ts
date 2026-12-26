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
  jsonHref,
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
  assert.equal(depositBlock("REFERENCE_DEPOSIT", at("FITS"), "TESTNET"), null);
  assert.match(depositBlock("REFERENCE_DEPOSIT", at("EXCEEDS"), "TESTNET")!, /Nothing is signed/);
  assert.match(depositBlock("REFERENCE_DEPOSIT", at("UNCERTAIN"), "TESTNET")!, /not confirmed/);
  assert.match(depositBlock("REFERENCE_DEPOSIT", undefined, "TESTNET")!, /not confirmed/);
  assert.equal(depositBlock("REFERENCE_DEPOSIT", undefined, "LOCAL"), null);
  assert.equal(depositBlock("TRANSFER", undefined, "TESTNET"), null);
});

test("nothing is answered as fact unless the evidence is COMPLETE", () => {
  for (const completeness of ["PENDING", "UNAVAILABLE", "AMBIGUOUS", "CONTRADICTORY"] as const) {
    const r = { ...recorded, evidence: { ...recorded.evidence, completeness } };
    for (const [, answer] of answers(r).slice(0, 3)) assert.match(answer, /^Not confirmed/);
    assert.doesNotMatch(headline(r), /1\.50/);
    assert.doesNotMatch(chainLinks(r).map((l) => l.label).join(" "), /rejected|Reclaimed|funded/);
  }
});

test("a receipt with an unknown mode, enum, hash, amount or precision is refused", () => {
  const bad: [string, unknown][] = [
    ["evidence.mode", "DRAFT"],
    ["source.status", "DONE"],
    ["source.txHash", "zz"],
    ["source.decimals", 5],
    ["delivery.txHash", "0x1/../x"],
    ["disposition.holder", "SOMEONE"],
    ["amounts.gross", "1.5"],
    ["amounts.decimals", 18],
    ["nextAction", "RESEND"],
  ];
  for (const [path, value] of bad) {
    const copy = JSON.parse(JSON.stringify(recorded));
    const [head, tail] = path.split(".") as [string, string?];
    if (tail) copy[head][tail] = value;
    else copy[head] = value;
    assert.equal(parseReceipt(copy), null, path);
  }
});

test("local check: unknown bindings never pass, bad values do not throw, conflicting logs stay visible", () => {
  const binding = { ...recorded.binding, vault: null };
  assert.notEqual(checkReceipt({ ...recorded, binding }, binding).receipt.evidence.completeness, "COMPLETE");
  const malformed = { ...recorded, amounts: { ...recorded.amounts, gross: "abc" } };
  assert.equal(checkReceipt(malformed, recorded.binding).receipt.evidence.completeness, "CONTRADICTORY");
  const [first] = recorded.application.attempts;
  const attempts = [{ ...first!, logIndex: null }, { ...first!, logIndex: null, outcome: "DEPOSITED" as const }];
  const clash = { ...recorded, application: { ...recorded.application, attempts } };
  assert.equal(checkReceipt(clash, recorded.binding).receipt.evidence.completeness, "CONTRADICTORY");
  assert.equal(chainLinks(clash).filter((l) => l.label.startsWith("Deposit attempt")).length, 2);
});

test("the capacity gate follows the build mode, never the session", () => {
  assert.match(depositBlock("REFERENCE_DEPOSIT", undefined, "TESTNET")!, /not confirmed/);
  assert.equal(depositBlock("REFERENCE_DEPOSIT", undefined, "LOCAL"), null);
});

test("the recorded-case button takes its date from the snapshot", () => {
  const source = readFileSync(new URL("../../apps/web/src/ui/verify/tx.tsx", import.meta.url), "utf8");
  assert.doesNotMatch(source, /December 2026/);
  assert.match(source, /RECORDED_REJECTION\.evidence\.observedAt/);
});

test("Open JSON: a live receipt links the read API, a recorded one the served snapshot", () => {
  const hash = recorded.source.txHash;
  assert.equal(jsonHref(recorded), `/recorded/${hash}`);
  assert.equal(jsonHref({ ...recorded, evidence: { ...recorded.evidence, mode: "LIVE" } }), `/api/v1/public/settlements/${hash}`);
});

test("a failed burn says nothing was sent, never unknown money", () => {
  const failed = {
    ...recorded,
    source: { ...recorded.source, status: "FAILED" as const },
    delivery: { ...recorded.delivery, state: "UNKNOWN" as const, txHash: null },
    application: { result: "UNKNOWN" as const, attempts: [] },
    disposition: { ...recorded.disposition, holder: "UNKNOWN" as const, txHash: null },
    nextAction: "NONE" as const,
  };
  assert.equal(headline(failed), "The burn failed. Nothing was sent.");
  for (const [, answer] of answers(failed)) assert.doesNotMatch(answer, /unknown/i);
});

test("a WAIT receipt never invites a retry or reclaim", () => {
  const waiting = { ...recorded, nextAction: "WAIT" as const, disposition: { ...recorded.disposition, holder: "VAULT" as const } };
  assert.equal(answers(waiting)[3]![1], "Wait. No beneficiary action is indicated yet.");
});
