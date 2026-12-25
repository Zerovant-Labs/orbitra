import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { failureText, toastTone } from "../src/toast.ts";

test("a failure toast carries the API's next step", () => {
  const api = Object.assign(new Error("The beneficiary must be a linked wallet of your organization."), {
    nextStep: "Link that Sepolia wallet by signing in with it, then request a new quote.",
  });
  assert.equal(failureText(api, "Quote request failed."), `${api.message} ${api.nextStep}`);
  const wallet = { message: "CODE: Rejected.", displayMessage: "Rejected.", nextStep: "Sign again." };
  assert.equal(failureText(wallet, "x"), "Rejected. Sign again.");
  assert.equal(failureText(new Error("boom"), "Quote request failed."), "Quote request failed.");
  assert.equal(failureText(null, "Quote request failed."), "Quote request failed.");
});

test("only known successes look like success; refusals stay until dismissed", () => {
  const copy = readFileSync(new URL("../src/client.ts", import.meta.url), "utf8").match(/TOAST_COPY = \{([^}]*)\}/)[1];
  for (const [, text] of copy.matchAll(/: "([^"]*)"/g)) assert.equal(toastTone(text), "success", text);
  assert.equal(toastTone("Connected 0xab via browser wallet."), "success");
  for (const text of ["Quote request failed.", "Policy denied. Review limits.", "Clipboard unavailable. Select and copy the raw amount manually."]) {
    assert.equal(toastTone(text), "error", text);
  }
});
