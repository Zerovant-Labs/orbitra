import assert from "node:assert/strict";
import test from "node:test";
import { journeyStart, journeyStep, ledger } from "../src/ui/demo/journey.ts";

const run = (...actions) => actions.reduce(journeyStep, journeyStart);
const paid = [
  { type: "propose", amount: 10_000 },
  { type: "approve", who: "Approver A" },
  { type: "approve", who: "Approver B" },
  { type: "deposit" },
];

test("policy and approval denials", () => {
  assert.equal(run({ type: "propose", amount: 25_001 }).refusal.code, "SINGLE_CAP_EXCEEDED");
  assert.equal(run({ type: "propose", amount: 1_999 }).refusal.code, "FEE_CEILING_EXCEEDED");
  for (const amount of [Number.NaN, 0, 2_000.5]) assert.equal(run({ type: "propose", amount }).refusal.code, "AMOUNT_INVALID");
  const twice = run(paid[0], paid[1], paid[1]);
  assert.equal(twice.refusal.code, "DUPLICATE_APPROVAL");
  assert.equal(twice.phase, "APPROVE");
});

test("claim resolves once and the ledger conserves value", () => {
  const held = run(...paid);
  assert.equal(ledger(held).liability, 9_990);
  assert.equal(journeyStep(held, { type: "retry" }).refusal.code, "ACTION_CAPACITY_EXCEEDED");
  for (const path of [[{ type: "reclaim" }], [{ type: "clearCapacity" }, { type: "retry" }]]) {
    const closed = path.reduce(journeyStep, held);
    const books = ledger(closed);
    assert.equal(books.gross, books.fee + books.applied + books.reclaimed + books.liability);
    for (const type of ["retry", "reclaim"]) {
      const replay = journeyStep(closed, { type });
      assert.equal(replay.refusal.code, "CLAIM_CLOSED");
      assert.deepEqual(ledger(replay), books);
    }
  }
});
