import assert from "node:assert/strict";
import { test } from "node:test";
import { heldAmount } from "../src/intent-amount.ts";

const entry = (credit, evidenceId, amount) => ({ credit, evidenceId, amount });

test("amount comes from the hold posted by this intent's own transaction", () => {
  const ledger = [entry("free", "0xa", "1"), entry("held", "0xb", "2"), entry("held", "0xa", "3")];
  assert.equal(heldAmount(ledger, [{ evidenceId: "0xa" }]), "3");
  assert.equal(heldAmount(ledger, [{ evidenceId: "0xc" }]), "");
});
