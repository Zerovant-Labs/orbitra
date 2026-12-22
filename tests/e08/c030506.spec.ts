import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { FUNDING_DECISIONS, forecastRows, replenishmentView } from "../../apps/web/src/c356.ts";

describe("C03/C05/C06 screen wording", () => {
  const forecast = { id: "f", madeAt: 0, horizonAt: 86400, predicted: "7", actual: null };

  it("abstention shows no number and no perfect score", () => {
    const v = forecastRows({ verdict: "ABSTAIN", observations: 0, modelAbsError: "0", baselineAbsError: "0", forecasts: [forecast] });
    assert.equal(v.modelError, "not measured");
    assert.equal(v.baselineError, "not measured");
    assert.deepEqual([v.rows[0].predicted, v.rows[0].actual], ["withheld", "not observed"]);
  });

  it("advisory shows the served values", () => {
    const v = forecastRows({ verdict: "ADVISORY", observations: 30, modelAbsError: "3", baselineAbsError: "9", forecasts: [forecast] });
    assert.deepEqual([v.modelError, v.rows[0].predicted, v.rows[0].horizon], ["3", "7", "1970-01-02T00:00:00.000Z"]);
  });

  it("an empty replenishment reply is not success, and no decision claims dispatch", () => {
    assert.match(replenishmentView({ proposal: null }).text, /not proof/);
    assert.match(replenishmentView({ proposal: { id: "p", asset: "a", shortfall: "5" } }).text, /short 5 of a/);
    assert.match(FUNDING_DECISIONS.THRESHOLD_MET, /Nothing was dispatched/);
  });
});
