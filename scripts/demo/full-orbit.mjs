// Narrated, captioned product demo (under 3 minutes). Testnet only; it signs nothing on any chain.
// Build first (see tests/e08/e2e/stack.mjs buildAll), then from the repository root on macOS:
//   ORBITRA_PLAYWRIGHT_CORE=<dir> CARGO_TARGET_DIR=<dir> lockf -k /tmp/cargo-turn.lock node scripts/demo/full-orbit.mjs
// Public screens replay dated snapshots. Signed-in screens come from a throwaway local stack with synthetic
// records (rehearsal), or with ORBITRA_DEMO_SIGNED=live from the running testnet web stack
// (scripts/testnet/web-drive: ORBITRA_ORG_ID, ORBITRA_ORIGIN, stellar identity orb-admin; login signature only).
// Every screen waits for the text it claims to show, so a changed page fails the run instead of filming it.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { launch, newContext } from "../../tests/e08/e2e/browser.mjs";
import { seed } from "../../tests/e08/e2e/seed.mjs";
import { ORIGIN, repoRoot, startStack } from "../../tests/e08/e2e/stack.mjs";
import { installTestWalletStub } from "../../tests/e08/e2e/test-wallet-stub.mjs";

const LIVE = process.env.ORBITRA_DEMO_SIGNED === "live";
const OUT = path.resolve(process.env.ORBITRA_DEMO_OUT ?? path.join(repoRoot, ".orbitra/video/full-orbit"));
const NAME = LIVE ? "orbitra-full-orbit" : "orbitra-full-orbit-rehearsal";
const ONLY = process.env.ORBITRA_DEMO_SHOTS?.split(",").map(Number); // retake or preview some shots
const VOICE = process.env.ORBITRA_DEMO_VOICE ?? "Samantha";
const RATE = process.env.ORBITRA_DEMO_RATE ?? "180";
const REJECTION = "4b79d7f91dd1eb18b3b10a351fb918367eed4052d22665c457f3984704920981";
const DISCLAIMER = "public testnet; unaudited; test assets only";
const SIZE = { width: 1920, height: 1080 };
const WORK = path.join(OUT, "work");

const run = (cmd, args, opts = {}) => execFileSync(cmd, args, { cwd: repoRoot, encoding: "utf8", maxBuffer: 1 << 26, ...opts });
const probe = (file) => Number(run("ffprobe", ["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", file]));

// ---- test evidence: the dated table the repository records, read now. Nothing is rerun and nothing is restated by hand. ----
function evidence() {
  const doc = fs.readFileSync(path.join(repoRoot, "docs/testing/full-orbit-status.md"), "utf8");
  const section = doc.split(/^## (?=Integrated checks)/m)[1]?.split(/^## /m)[0];
  assert.ok(section, "no 'Integrated checks' section in full-orbit-status.md");
  const rows = section.split("\n").filter((l) => /^\|(?!\s*-|\s*Check)/.test(l)).map((l) => l.split("|").slice(1, 3).map((c) => c.replaceAll("`", "").trim()));
  const count = (check) => {
    const n = rows.find(([name]) => name.startsWith(check))?.[1].match(/(\d+) (?:passed)/)?.[1];
    assert.ok(n, `no passed count recorded for ${check}`);
    return n;
  };
  return {
    heading: section.split("\n")[0].replaceAll("`", ""),
    rows,
    say: `Recorded checks: ${count("cargo test")} Rust tests, ${count("Postgres")} database tests and ${count("forge test")} Solidity tests passed.`,
    failing: rows.filter(([, result]) => /\bfail\b/.test(result)).length,
  };
}

// ---- page helpers ----
const decorate = (page, caption, chips) =>
  page.evaluate(
    ([caption, chips, disclaimer]) => {
      const zoom = Number(document.documentElement.style.zoom || 1);
      let root = document.getElementById("demo-overlay");
      if (!root) {
        root = document.createElement("div");
        root.id = "demo-overlay";
        root.style.cssText = `zoom:${1 / zoom};position:fixed;inset:0;pointer-events:none;z-index:2147483647;font-family:system-ui,sans-serif`;
        root.innerHTML =
          '<div data-k="chips" style="position:absolute;left:24px;bottom:150px;display:flex;gap:10px"></div>' +
          '<div style="position:absolute;left:0;right:0;bottom:0;height:136px;background:#0b0f17;color:#fff;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:10px;padding:0 60px;text-align:center">' +
          '<div data-k="caption" style="font:600 34px/1.3 system-ui,sans-serif"></div>' +
          '<div data-k="note" style="font:600 21px system-ui,sans-serif;color:#ffd166"></div></div>';
        document.documentElement.append(root);
        document.body.style.paddingBottom = "260px";
      }
      root.querySelector('[data-k="caption"]').textContent = caption;
      root.querySelector('[data-k="note"]').textContent = disclaimer;
      root.querySelector('[data-k="chips"]').replaceChildren(
        ...chips.map((text) => {
          const chip = document.createElement("span");
          chip.textContent = text;
          chip.style.cssText = "background:#ffd166;color:#111;border-radius:6px;padding:6px 14px;font:700 20px system-ui,sans-serif;box-shadow:0 2px 10px #0006";
          return chip;
        }),
      );
    },
    [caption, chips, DISCLAIMER],
  );

/** Scroll to `target`, ring it and dim the rest; `callout` repeats its number large enough for 720p. */
async function spot(page, target, callout = "") {
  await target.first().evaluate((el) => el.scrollIntoView({ behavior: "smooth", block: "center" }));
  await page.waitForTimeout(650);
  const box = await target.first().boundingBox();
  assert.ok(box, "spotlight target is not visible");
  await page.evaluate(
    ([b, callout]) => {
      const root = document.getElementById("demo-overlay");
      root.querySelectorAll("[data-spot]").forEach((e) => e.remove());
      const ring = document.createElement("div");
      ring.dataset.spot = "1";
      ring.style.cssText = `position:absolute;left:${b.x - 10}px;top:${b.y - 8}px;width:${b.width + 20}px;height:${b.height + 16}px;border:4px solid #ffb703;border-radius:10px;box-shadow:0 0 0 9999px rgba(8,12,20,.28)`;
      root.prepend(ring);
      if (!callout) return;
      const card = document.createElement("div");
      card.dataset.spot = "1";
      card.textContent = callout;
      card.style.cssText = "position:absolute;left:50%;transform:translateX(-50%);top:96px;white-space:nowrap;background:#0b0f17;color:#fff;border:4px solid #ffb703;border-radius:14px;padding:20px 36px;font:800 54px system-ui,sans-serif;box-shadow:0 12px 40px #0008";
      root.append(card);
    },
    [box, callout],
  );
}
const unspot = (page) => page.evaluate(() => document.querySelectorAll("[data-spot]").forEach((e) => e.remove()));
const see = (page, text) => page.getByText(text).first().waitFor();
const zoomTo = (page, z) => page.evaluate((z) => void (document.documentElement.style.zoom = String(z)), z);
const card = (title, body) =>
  `<body style="margin:0;height:100vh;background:#0b0f17;color:#fff;font-family:system-ui,sans-serif;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center;padding-bottom:140px;box-sizing:border-box">
   <h1 style="font-size:84px;max-width:1600px;margin:0 0 36px;line-height:1.15">${title}</h1>${body}</body>`;

// ---- shots: one per screen. `setup` is not filmed (loads, sign-in waits); each line is filmed while it is spoken. ----
function storyboard({ pub, app, tests, sdk, intents }) {
  const recorded = ["RECORDED REPLAY · 24 Dec testnet run", "TIME CUT"];
  const region = () => pub.getByRole("region", { name: "Recorded case" });
  const press = (name) => pub.getByRole("button", { name, exact: true }).click();
  const step = async (label) => {
    await press("Next step");
    await see(pub, new RegExp(`Step \\d of \\d: ${label}`));
  };
  const judge = async () => {
    await pub.goto(`${ORIGIN}/judge`, { waitUntil: "networkidle" });
    await zoomTo(pub, 1.35);
    await see(pub, "RECORDED SNAPSHOT · not a live read");
  };
  const scrollTo = async (locator, block = "start") => {
    await locator.first().evaluate((el, block) => {
      el.style.scrollMarginTop = "110px";
      el.scrollIntoView({ behavior: "instant", block });
    }, block);
  };
  const stellarSteps = () => region().getByRole("list").filter({ hasText: "Stellar burn" });
  const tour = LIVE ? ["TESTNET RECORDS", "scripted test wallet"] : ["LOCAL INSTANCE · SYNTHETIC RECORDS · not chain evidence", "test wallet stub"];
  const screen = (route, heading, say, target) => ({
    page: app.page,
    chips: tour,
    setup: async () => {
      await app.go(route);
      await zoomTo(app.page, 1.4);
      await app.page.getByRole("heading", { name: heading }).first().waitFor();
      await app.page.locator('[aria-busy="true"]').first().waitFor({ state: "detached" });
    },
    // Live records differ from the seed: a missing card there loses the ring, never the run. Review those frames.
    lines: [[say, target ? async () => (LIVE && !(await target().count()) ? console.log(`no spotlight on ${route}`) : spot(app.page, target())) : null]],
  });
  const main = () => app.page.locator("#main-content");
  const panel = (scope, title) => scope.getByRole("heading", { name: title }).first().locator("xpath=ancestor::*[contains(concat(' ',@class,' '),' card ')][1]");

  return [
    {
      page: pub,
      chips: [],
      setup: () =>
        pub.setContent(
          card(
            "Five successful transactions.<br>Zero deposited.<br><span style='color:#ffb703'>Should finance pay again?</span>",
            "<p style='font-size:32px;color:#c9d1d9'>Orbitra · policy-controlled treasury payments, Stellar Testnet to Ethereum Sepolia</p>",
          ),
        ),
      lines: [["Five successful transactions. Zero deposited. Should finance pay again?"]],
    },
    {
      page: pub,
      chips: [],
      setup: async () => {
        await pub.goto(`${ORIGIN}/`, { waitUntil: "networkidle" });
        await zoomTo(pub, 1.25);
        await pub.waitForTimeout(1500);
      },
      lines: [["Orbitra is a treasury that pays across chains under policy, and then proves where the money ended up."]],
    },
    {
      page: pub,
      chips: ["SIMULATED · synthetic amounts"],
      setup: async () => {
        await judge();
        await scrollTo(pub.getByRole("heading", { name: "Simulated walkthrough" }));
      },
      lines: [
        [
          "It starts with control. An operator or an agent proposes a payment. The agent can never approve it.",
          () => scrollTo(pub.getByRole("heading", { name: /Propose the payment/ })),
        ],
        [
          "Ask for more than the single payment cap, and policy refuses before anything is signed.",
          async () => {
            await pub.locator("#journey-amount").fill("25001");
            await press("Check policy");
            await spot(pub, pub.getByText(/^Denied:/).locator("xpath=ancestor::div[2]"));
          },
        ],
        [
          "Within limits, two approvers must approve that exact amount and recipient.",
          async () => {
            await unspot(pub);
            await pub.locator("#journey-amount").fill("10000");
            await press("Check policy");
            await pub.waitForTimeout(700);
            await press("Approve as Approver A");
            await pub.waitForTimeout(900);
            await press("Approve as Approver B");
            await see(pub, /Delivery is not the deposit/);
            await spot(pub, pub.getByText(/Delivery is not the deposit/));
          },
        ],
      ],
    },
    {
      page: pub,
      chips: recorded,
      setup: async () => {
        await judge();
        await see(pub, "Delivered 1.50 · Deposited 0 · Reclaimed 1.50 on Sepolia");
        await scrollTo(region().getByRole("heading", { name: "Public transactions" }));
      },
      lines: [
        ["Now a recorded testnet run. One and a half USDC is burned on Stellar.", () => spot(pub, stellarSteps(), "1.50 USDC burned on Stellar")],
        [
          "Circle delivers it to a vault on Sepolia.",
          async () => {
            await step("Vault funded on Sepolia");
            await spot(pub, stellarSteps(), "Delivered: 1.50");
          },
        ],
        [
          "The deposit is rejected. Retried, it is rejected again: the deposit cap is only one.",
          async () => {
            await step("Deposit attempt 1: rejected");
            await spot(pub, stellarSteps(), "Deposit rejected · cap 1.00");
            await pub.waitForTimeout(1400);
            await step("Deposit attempt 2: rejected");
            await spot(pub, stellarSteps(), "Deposit rejected · cap 1.00");
          },
        ],
        [
          "The beneficiary reclaims the funds on Sepolia.",
          async () => {
            await step("Reclaim");
            await spot(pub, stellarSteps(), "Reclaimed: 1.50 on Sepolia");
          },
        ],
      ],
    },
    {
      page: pub,
      chips: recorded,
      setup: async () => {
        await judge();
        await scrollTo(region().getByRole("heading", { level: 2 }));
      },
      lines: [
        [
          "A block explorer only says the transactions succeeded. Finance needs to know what arrived, what was deposited, and who holds the money.",
          () => spot(pub, region().locator("dl")),
        ],
        ["Delivered one and a half. Deposited nothing. Reclaimed one and a half.", () => spot(pub, region().getByRole("heading", { level: 2 }), "Delivered 1.50 · Deposited 0")],
        ["So do not pay again. Review the invoice.", () => spot(pub, region().getByRole("heading", { level: 2 }).locator("xpath=following-sibling::p[1]"), "Do not pay again")],
      ],
    },
    {
      page: pub,
      chips: ["CALCULATION on the recorded input · no transaction"],
      setup: async () => {
        await judge();
        await press("Same input, prevented");
        await see(pub, "PREFLIGHT CALCULATION · no transaction");
        await scrollTo(region());
      },
      lines: [
        ["Better: the same input is now stopped before the burn. Orbitra reads the deposit cap first, and asks for no signature.", () => spot(pub, region().getByText("CAPACITY EXCEEDS"), "1.50 > cap 1.00 · blocked")],
      ],
    },
    {
      page: pub,
      chips: [...recorded, "ASSISTED: scripted test wallet signed"],
      setup: async () => {
        await judge();
        await press("Verified success");
        await scrollTo(region().getByRole("heading", { level: 2 }));
      },
      lines: [
        [
          "A payment that fits goes through: one test USDC burned on Stellar, and credited to the deposit contract.",
          async () => {
            await spot(pub, region().getByRole("heading", { level: 2 }), "Deposited 1.00");
          },
        ],
      ],
    },
    screen("", /overview/i, "In the workspace, an operator sees balances per asset, and the exceptions that need a person.", () => panel(main(), "Action required")),
    screen("/recovery", /recovery/i, "A rejected deposit stays as a claim that the beneficiary can retry or reclaim.", () => main().getByText(/Live intent ACTION_FAILED/).first().locator("xpath=ancestor::*[contains(concat(' ',@class,' '),' card ')][1]")),
    screen("/approvals", /approvals/i, "Approvals bind to the exact payment, and a proposer cannot approve their own.", () => panel(main(), "Pending")),
    screen("/policies", /polic/i, "Per payment, daily and exposure limits are enforced by the treasury contract.", () => panel(main(), "Active")),
    screen("/agents", /agent/i, "Agents work only within the grants they are given, and hold no signing key.", () => main().getByText("No treasury signing key").first().locator("xpath=ancestor::*[contains(concat(' ',@class,' '),' card ')][1]")),
    screen(`/transfers/${intents.failed}`, /transfer/i, "Every transfer keeps its timeline, with the evidence for each step.", () => panel(main(), "Timeline")),
    screen("/ledger", /reconciliation/i, "The ledger reconciles each asset separately,"),
    screen("/audit", /audit/i, "and the audit history records who did what."),
    {
      page: pub,
      chips: ["testnet evidence · dates differ per route"],
      setup: async () => {
        await pub.goto(`${ORIGIN}/integrations`, { waitUntil: "networkidle" });
        await zoomTo(pub, 1.35);
        await scrollTo(pub.getByRole("heading", { name: "Circle CCTP V2", exact: true }));
        await pub.evaluate(() => window.scrollBy(0, -160));
      },
      lines: [
        ["Three rails. Circle CCTP runs end to end in this web app, with recovery for a failed deposit.", () => spot(pub, panel(pub, "Circle CCTP V2"))],
        [
          "LayerZero and Axelar have earlier testnet proofs, from command line harnesses with test tokens, not through this app.",
          async () => {
            await spot(pub, panel(pub, "LayerZero OFT V2"));
            await pub.waitForTimeout(2200);
            await spot(pub, panel(pub, "Axelar ITS"));
          },
        ],
      ],
    },
    {
      page: pub,
      chips: ["RECORDED SNAPSHOT · JSON, pretty-printed"],
      setup: async () => {
        await pub.goto(`${ORIGIN}/recorded/${REJECTION}`);
        const mode = await pub.evaluate(() => {
          const receipt = JSON.parse(document.body.innerText);
          const pre = document.createElement("pre");
          pre.textContent = JSON.stringify(receipt, null, 2);
          pre.innerHTML = pre.innerHTML.replace(/^.*"(state|result|reasonCode|nextAction|holder)".*$/gm, '<span style="color:#ffb703;font-weight:700">$&</span>');
          pre.style.cssText = "font:28px/1.45 ui-monospace,Menlo,monospace;margin:40px 100px;white-space:pre-wrap;overflow-wrap:anywhere;color:#e6edf3";
          document.body.replaceChildren(pre);
          document.body.style.background = "#0b0f17";
          return receipt.evidence.mode;
        });
        assert.equal(mode, "RECORDED");
      },
      lines: [["The same receipt is plain JSON, for any system to read.", () => pub.evaluate(() => window.scrollBy({ top: 760, behavior: "smooth" }))]],
    },
    {
      page: pub,
      chips: ["TERMINAL · real output"],
      setup: () => pub.setContent(terminal([{ title: `node --experimental-strip-types examples/typescript/settlement.ts ${REJECTION.slice(0, 12)}… --offline`, lines: sdk }])),
      lines: [["A small SDK example reads it with no wallet and no chain access, and says: do not pay again, review."]],
    },
    {
      page: pub,
      chips: ["RECORDED RESULTS · docs/testing/full-orbit-status.md · not rerun for this video"],
      setup: () =>
        pub.setContent(`<body style="margin:0;background:#0b0f17;color:#e6edf3;font:30px/1.5 system-ui,sans-serif;padding:60px 110px">
          <h1 style="font-size:40px">${esc(tests.heading)}</h1><table style="border-collapse:collapse;width:100%">${tests.rows
            .map(([check, result]) => `<tr style="border-bottom:1px solid #30363d;color:${/\bfail\b/.test(result) ? "#ff7b72" : "inherit"}"><td style="padding:12px 30px 12px 0;font-family:ui-monospace,Menlo,monospace;font-size:26px">${esc(check)}</td><td>${esc(result)}</td></tr>`)
            .join("")}</table></body>`),
      lines: [[tests.say], ...(tests.failing ? [["The release seal checks still fail, and we show that too."]] : [])],
    },
    {
      page: pub,
      chips: [],
      setup: () =>
        pub.setContent(
          card(
            "Policy before payment.<br>Proof after it.<br><span style='color:#ffb703'>A way back when a deposit fails.</span>",
            "<p style='font-size:34px;color:#c9d1d9;max-width:1500px;line-height:1.5'>Limits: testnet only · test assets · not audited · not released · no mainnet<br>browser wallet extensions not tested · LayerZero and Axelar not run through this app</p>",
          ),
        ),
      lines: [
        ["The limits: testnet only, not audited, not released, and no browser wallet extension has been tested."],
        ["Orbitra. Policy before payment, proof after it, and a way back when a deposit fails."],
      ],
    },
  ];
}

const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;");
function terminal(blocks) {
  return `<body style="margin:0;background:#0b0f17;color:#e6edf3;font:28px/1.6 ui-monospace,Menlo,monospace;padding:80px 90px">
    ${blocks.map((b) => `<div style="color:#7ee787;margin-top:28px">$ ${esc(b.title)}</div><pre style="font:inherit;white-space:pre-wrap;margin:12px 0">${b.lines.map(esc).join("\n")}</pre>`).join("")}</body>`;
}

// ---- recording: CDP screencast frames carry wall-clock times, so picture and narration share one timeline. ----
async function film(shot, index, clock) {
  const { page } = shot;
  await shot.setup();
  const lines = shot.lines.map(([text, action], i) => {
    const aiff = path.join(WORK, `s${index}-${i}.aiff`);
    run("say", ["-v", VOICE, "-r", RATE, "-o", aiff, text]);
    return { text, action, aiff, slot: probe(aiff) + 0.3 };
  });
  await decorate(page, lines[0].text, shot.chips);
  await page.waitForTimeout(250);

  const frames = [];
  const cdp = await page.context().newCDPSession(page);
  cdp.on("Page.screencastFrame", ({ data, metadata, sessionId }) => {
    const file = path.join(WORK, `s${index}-f${frames.length}.jpg`);
    fs.writeFileSync(file, Buffer.from(data, "base64"));
    frames.push({ file, at: metadata.timestamp });
    cdp.send("Page.screencastFrameAck", { sessionId }).catch(() => {});
  });
  const start = Date.now() / 1000;
  await cdp.send("Page.startScreencast", { format: "jpeg", quality: 92, maxWidth: SIZE.width, maxHeight: SIZE.height });

  for (const line of lines) {
    const from = Date.now();
    await decorate(page, line.text, shot.chips);
    await line.action?.();
    const left = line.slot * 1000 - (Date.now() - from);
    if (left > 0) await page.waitForTimeout(left);
    line.length = (Date.now() - from) / 1000;
  }
  const length = Date.now() / 1000 - start;
  await cdp.send("Page.stopScreencast");
  await cdp.detach();
  assert.ok(frames.length, `shot ${index} produced no frames`);

  const list = frames.map((f, i) => {
    const from = i === 0 ? 0 : Math.max(0, f.at - start);
    const to = i + 1 < frames.length ? Math.max(0, frames[i + 1].at - start) : length;
    return `file '${f.file}'\nduration ${Math.max(0.001, to - from).toFixed(4)}`;
  });
  list.push(`file '${frames.at(-1).file}'`);
  const listFile = path.join(WORK, `s${index}.txt`);
  fs.writeFileSync(listFile, `${list.join("\n")}\n`);
  const video = path.join(WORK, `s${index}.mp4`);
  run("ffmpeg", ["-y", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i", listFile, "-vf", `scale=${SIZE.width}:${SIZE.height},fps=30,format=yuv420p`, "-t", length.toFixed(3), "-c:v", "libx264", "-preset", "medium", "-crf", "19", video]);
  const videoLength = probe(video);

  // Narration: each line padded to the time it was on screen; the last one absorbs the frame rounding.
  let used = 0;
  const audio = lines.map((line, i) => {
    const slot = i + 1 === lines.length ? videoLength - used : line.length;
    const wav = path.join(WORK, `s${index}-${i}.wav`);
    run("ffmpeg", ["-y", "-loglevel", "error", "-i", line.aiff, "-af", "apad", "-t", slot.toFixed(3), "-ar", "48000", "-ac", "1", wav]);
    clock.cues.push({ from: clock.at + used, to: clock.at + used + slot, text: line.text });
    used += slot;
    return wav;
  });
  clock.log.push(`${stamp(clock.at)}  ${videoLength.toFixed(1)}s  ${shot.chips.join(" | ") || "title/product"}  :: ${lines.map((l) => l.text).join(" ")}`);
  clock.at += videoLength;
  return { video, audio };
}

const stamp = (s) => new Date(Math.round(s * 1000)).toISOString().slice(11, 23).replace(".", ",");

async function main() {
  fs.rmSync(WORK, { recursive: true, force: true });
  fs.mkdirSync(WORK, { recursive: true });
  const tests = evidence();
  const sdk = run(process.execPath, ["--experimental-strip-types", "examples/typescript/settlement.ts", REJECTION, "--offline"], { stdio: ["ignore", "pipe", "ignore"] }).trim().split("\n");
  assert.ok(sdk.some((l) => l.includes("DO_NOT_PAY_AGAIN_REVIEW")), "consumer no longer says do not pay again");

  const stack = await startStack();
  let browser;
  let liveSession;
  try {
    const data = seed(stack.sql);
    // Readable names for the rehearsal records; they stay labelled synthetic on screen.
    stack.sql("UPDATE orb_organization SET name='Demo Org (synthetic)'; UPDATE orb_treasury SET name=replace(name,'E2E Treasury','Demo Treasury');");
    if (!LIVE) {
      const hex = (n) => `0x${String(n).padStart(64, "a")}`;
      const rows = [["policy.activated", "admin"], ["intent.created", "operator"], ["intent.approved", "admin"], ["claim.opened", "operator"]].map(
        ([kind, role], i) => `('00000000-0000-4000-8e2e-00000000a00${i}','${data.org}','${data.treasury}','${data.keys[role].publicKey()}','${kind}','${hex(i + 1)}','${hex(i)}','${hex(i + 1)}','00000000-0000-4000-8e2e-00000000b00${i}',now() - interval '${4 - i} hours')`,
      );
      stack.sql(`INSERT INTO orb_audit_event (id,org_id,treasury_id,actor,kind,evidence_id,previous,digest,trace_id,occurred_at) VALUES ${rows.join(",")};`);
    }
    await stack.startApi();
    browser = await launch(stack.tlsPort);
    const external = [];
    const publicContext = await newContext(browser, SIZE, external);
    const pub = await publicContext.newPage();
    pub.setDefaultTimeout(20_000);

    let app;
    let intents = data.intents;
    if (LIVE) {
      const { open, signIn } = await import("../testnet/web-drive/wallet.mjs");
      liveSession = await open("orb-admin");
      await liveSession.page.setViewportSize(SIZE);
      await signIn(liveSession, process.env.ORBITRA_ORG_ID);
      app = { page: liveSession.page, go: (route) => liveSession.go(`/app${route}`) };
      intents = { failed: process.env.ORBITRA_DEMO_INTENT ?? "496b986f-419d-4b17-bf2d-6eb9e90e64b6" };
    } else {
      const context = await newContext(browser, SIZE, external);
      await installTestWalletStub(context, data.keys.admin);
      const page = await context.newPage();
      page.setDefaultTimeout(20_000);
      const go = async (route) => {
        await page.goto(`${ORIGIN}/app${route}`);
        await page.waitForLoadState("networkidle");
      };
      await go("/onboarding");
      await page.getByTestId("wallet-picker").click();
      await page.locator("dialog[open] button", { hasText: "Varial" }).first().click();
      await page.locator("#main-content").getByText("Wallet: stellar:testnet").waitFor();
      if (await page.locator("dialog[open]").count()) await page.keyboard.press("Escape");
      await page.fill("#onb-org-id", data.org);
      await page.getByRole("button", { name: "Connect wallet", exact: true }).last().click();
      await page.getByRole("button", { name: "Verify wallet" }).click();
      await page.locator("#main-content").getByText("Verified", { exact: true }).first().waitFor();
      app = { page, go };
    }

    const clock = { at: 0, cues: [], log: [] };
    const parts = [];
    for (const [i, shot] of storyboard({ pub, app, tests, sdk, intents }).entries()) {
      if (ONLY && !ONLY.includes(i)) continue;
      console.log(`shot ${i}`);
      parts.push(await film(shot, i, clock));
    }

    const concat = (name, files) => {
      const list = path.join(WORK, `${name}.txt`);
      fs.writeFileSync(list, files.map((f) => `file '${f}'`).join("\n"));
      return list;
    };
    const out = ONLY ? `${NAME}-preview` : NAME;
    const mp4 = path.join(OUT, `${out}.mp4`);
    run("ffmpeg", [
      "-y", "-loglevel", "error",
      "-f", "concat", "-safe", "0", "-i", concat("video", parts.map((p) => p.video)),
      "-f", "concat", "-safe", "0", "-i", concat("audio", parts.flatMap((p) => p.audio)),
      "-map", "0:v", "-map", "1:a", "-c:v", "copy", "-af", "loudnorm=I=-16:TP=-1.5", "-ar", "48000", "-c:a", "aac", "-b:a", "160k",
      "-movflags", "+faststart", "-shortest", mp4,
    ]);
    fs.writeFileSync(path.join(OUT, `${out}.srt`), clock.cues.map((c, i) => `${i + 1}\n${stamp(c.from)} --> ${stamp(c.to)}\n${c.text}\n`).join("\n"));
    fs.writeFileSync(path.join(OUT, `${out}.shots.txt`), `${clock.log.join("\n")}\n`);
    const seconds = probe(mp4);
    console.log(`${mp4}\n${seconds.toFixed(1)}s\nblocked external requests: ${external.join(" ") || "none"}`);
    fs.rmSync(WORK, { recursive: true, force: true });
    assert.ok(ONLY || seconds >= 150 && seconds <= 175, `duration ${seconds.toFixed(1)}s is outside 2:30-2:55; adjust ORBITRA_DEMO_RATE or the lines`);
  } finally {
    await liveSession?.browser.close();
    await browser?.close();
    await stack.stop();
  }
}

await main();
