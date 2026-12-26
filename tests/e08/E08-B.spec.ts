import assert from "node:assert/strict";
import { spawn, type ChildProcess } from "node:child_process";
import fs from "node:fs";
import { register } from "node:module";
import net from "node:net";
import path from "node:path";
import { after, before, describe, test } from "node:test";
import { fileURLToPath } from "node:url";
import type { ActionGuardInput } from "../../apps/web/src/client.ts";

const RESOLVE_HOOK_SOURCE = `
export async function resolve(specifier, context, nextResolve) {
  if (
    context.parentURL &&
    context.parentURL.includes("/apps/web/src/") &&
    specifier.startsWith("./") &&
    !specifier.endsWith(".ts") &&
    !specifier.endsWith(".tsx") &&
    !specifier.endsWith(".js") &&
    !specifier.endsWith(".json")
  ) {
    try {
      return await nextResolve(specifier + ".ts", context);
    } catch {
      return nextResolve(specifier, context);
    }
  }
  return nextResolve(specifier, context);
}
`;

register(
  `data:text/javascript;charset=utf-8,${encodeURIComponent(RESOLVE_HOOK_SOURCE)}`,
  import.meta.url
);

const {
  allPages,
  buildReportSnapshot,
  canRoleSatisfyPermission,
  createInitialWorkspaceState,
  EMPTY_STATE_COPY,
  ERRORS_BY_CODE,
  evaluateActionGuard,
  FIXTURE_IDS,
  formatAtomicAmount,
  hasSeventhDigitDust,
  isCanonicalAmount,
  isValidAddress,
  isValidHash,
  OPERATION_PERMISSION,
  sanitizeReturnPath,
  SCREEN_STATES,
  TIMELINE_LABELS,
  TOAST_COPY,
  validateRulesOrder,
} = await import("../../apps/web/src/client.ts");

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const REPO_ROOT = path.resolve(__dirname, "../..");
const WEB_DIR = path.join(REPO_ROOT, "apps/web");

interface PrivateRouteSpec {
  id: string;
  route: string;
  title: string;
  description: string;
  h1: string;
  lead: string;
  orderedRegions: readonly string[];
  requiredControls: readonly string[];
}

const PRIVATE_ROUTE_SPECS: readonly PrivateRouteSpec[] = [
  {
    id: "UI-14",
    route: "/app",
    title: "Treasury overview | Tallyrail",
    description: "Review available funds, commitments and exceptions by asset.",
    h1: "Treasury overview",
    lead: "Review available funds, commitments and exceptions by asset.",
    orderedRegions: ["Approvals", "Exceptions", "Recent", "Balances", "Treasury", "Freshness"],
    requiredControls: ["Get started", "New transfer"],
  },
  {
    id: "UI-15",
    route: "/app/onboarding",
    title: "Set up your treasury | Tallyrail",
    description: "Connect a testnet wallet and verify its permissions.",
    h1: "Set up your treasury",
    lead: "Connect a testnet wallet and verify its permissions.",
    orderedRegions: ["Connect", "Network", "Create", "Bind", "Fund", "Policy"],
    requiredControls: ["Connect wallet", "Verify wallet", "Create treasury", "Link account", "Set policy"],
  },
  {
    id: "UI-16",
    route: "/app/treasuries",
    title: "Treasuries | Tallyrail",
    description: "Select one treasury to view its accounts and policies.",
    h1: "Treasuries",
    lead: "Select one treasury to view its accounts and policies.",
    orderedRegions: ["Active treasury", "Treasury controls", "Treasury list", "Environment", "Roles"],
    requiredControls: ["Switch treasury", "Create treasury"],
  },
  {
    id: "UI-17",
    route: "/app/accounts",
    title: "Accounts | Tallyrail",
    description: "Check account control and the age of each balance.",
    h1: "Accounts",
    lead: "Check account control and the age of each balance.",
    orderedRegions: ["Bindings", "Observations", "Link account", "Signing capability"],
    requiredControls: ["Link account", "Unlink account"],
  },
  {
    id: "UI-18",
    route: "/app/policies",
    title: "Spending policies | Tallyrail",
    description: "Review version history before changing a spending limit.",
    h1: "Spending policies",
    lead: "Review version history before changing a spending limit.",
    orderedRegions: ["Active", "Drafts", "Details", "Limits", "Simulation", "Approval"],
    requiredControls: ["New policy", "Simulate", "Activate", "Revoke"],
  },
  {
    id: "UI-19",
    route: "/app/policies/new",
    title: "New policy | Tallyrail",
    description: "Choose one asset and set limits in its native units.",
    h1: "New policy",
    lead: "Choose one asset and set limits in its native units.",
    orderedRegions: ["Asset and permitted destination", "Caps", "Approvers", "Dates", "Review policy"],
    requiredControls: ["Save draft", "Review policy"],
  },
  {
    id: "UI-20",
    route: "/app/agents",
    title: "Agent proposals | Tallyrail",
    description: "Agents can propose transfers. A human must approve them.",
    h1: "Agent proposals",
    lead: "Agents can propose transfers. A human must approve them.",
    orderedRegions: ["Targets", "Explanation", "Revoke", "Cost", "Manual trigger", "Grant"],
    requiredControls: ["Grant proposal access", "Generate proposal", "Revoke access", "Review transfer"],
  },
  {
    id: "UI-21",
    route: "/app/transfers",
    title: "Transfers | Tallyrail",
    description: "Find an intent by ID or filter by status.",
    h1: "Transfers",
    lead: "Find an intent by ID or filter by status.",
    orderedRegions: ["Search", "Status", "Activity", "Pagination"],
    requiredControls: ["Find transfer", "Next page", "New transfer"],
  },
  {
    id: "UI-22",
    route: "/app/transfers/new",
    title: "New transfer | Tallyrail",
    description: "Check the route, beneficiary, fee ceiling and minimum receipt.",
    h1: "New transfer",
    lead: "Check the route, beneficiary, fee ceiling and minimum receipt.",
    orderedRegions: ["Source", "Asset", "Direction", "Amount", "Action", "Quote", "Policy", "Approval"],
    requiredControls: ["Get quote", "Create intent", "Check policy"],
  },
  {
    id: "UI-23",
    route: "/app/transfers/00000000-0000-4000-8000-000000000004",
    title: "Transfer details | Tallyrail",
    description: "Follow source finality, receipt and destination action separately.",
    h1: "Transfer details",
    lead: "Follow source finality, receipt and destination action separately.",
    orderedRegions: ["Amount", "Timeline", "Proof", "Receipt", "Authority", "Action"],
    requiredControls: ["Prepare transaction", "Cancel intent", "View recovery"],
  },
  {
    id: "UI-24",
    route: "/app/approvals",
    title: "Approvals | Tallyrail",
    description: "Confirm the exact effect and expiry of each request.",
    h1: "Approvals",
    lead: "Confirm the exact effect and expiry of each request.",
    orderedRegions: ["Pending", "How approval works", "Active signer", "History"],
    requiredControls: ["Approve", "Reject"],
  },
  {
    id: "UI-25",
    route: "/app/recovery",
    title: "Recovery | Tallyrail",
    description: "Only a funded claim can be reclaimed. The original bridge transfer stays final.",
    h1: "Recovery",
    lead: "Only a funded claim can be reclaimed. The original bridge transfer stays final.",
    orderedRegions: ["Eligible claims", "Amount", "Beneficiary", "Exceptions", "History"],
    requiredControls: ["Retry deposit", "Reclaim funds"],
  },
  {
    id: "UI-26",
    route: "/app/ledger",
    title: "Reconciliation | Tallyrail",
    description: "Compare actual movements and fees in each asset.",
    h1: "Reconciliation",
    lead: "Compare actual movements and fees in each asset.",
    orderedRegions: ["Asset", "Totals", "Entries", "Discrepancies", "Export"],
    requiredControls: ["Download report"],
  },
  {
    id: "UI-27",
    route: "/app/audit",
    title: "Audit history | Tallyrail",
    description: "Inspect who authorized each change and which evidence supports it.",
    h1: "Audit history",
    lead: "Inspect who authorized each change and which evidence supports it.",
    orderedRegions: ["Export", "Actor", "About these records", "trace IDs"],
    requiredControls: ["Download audit"],
  },
  {
    id: "UI-28",
    route: "/app/settings",
    title: "Settings | Tallyrail",
    description: "Review session security and treasury controls.",
    h1: "Settings",
    lead: "Review session security and treasury controls.",
    orderedRegions: ["Identity", "Pause", "Session"],
    requiredControls: ["Pause transfers", "Resume transfers", "Sign out"],
  },
];

function decodeHtmlText(html: string): string {
  return html
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/<[^>]+>/g, " ")
    .replace(/&amp;/g, "&")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#x27;|&#39;/g, "'")
    .replace(/\s+/g, " ")
    .trim();
}

function getFreePort(): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.unref();
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      if (!address || typeof address === "string") {
        server.close();
        reject(new Error("Failed to acquire free port"));
        return;
      }
      const port = address.port;
      server.close(() => resolve(port));
    });
  });
}

async function stopChildProcess(proc: ChildProcess | null): Promise<void> {
  if (!proc || proc.killed || proc.exitCode !== null) {
    return;
  }
  const exited = new Promise<void>((resolve) => {
    proc.once("exit", () => resolve());
    proc.once("close", () => resolve());
  });
  proc.kill("SIGTERM");
  const timeout = new Promise<void>((resolve) => setTimeout(resolve, 2500));
  await Promise.race([exited, timeout]);
  if (proc.exitCode === null) {
    proc.kill("SIGKILL");
    await Promise.race([exited, new Promise<void>((resolve) => setTimeout(resolve, 1500))]);
  }
}

describe("T-030 role permissions, wallet guards, and financial validation", () => {
  const adminReady: ActionGuardInput = {
    role: "ADMIN",
    walletConnected: true,
    sessionAuthenticated: true,
    activeNetwork: "stellar:testnet",
    treasuryPaused: false,
    simulatedState: "normal",
  };

  test("suppresses unsafe mutation actions when role lacks permission (T-030 / INV-030)", () => {
    // PUBLIC, AUDITOR, DEVELOPER cannot execute writes
    for (const role of ["PUBLIC", "AUDITOR", "DEVELOPER"] as const) {
      const approveRes = evaluateActionGuard({ ...adminReady, role }, "approve");
      assert.equal(approveRes.allowed, false, `${role} must not approve intents`);
      assert.equal(approveRes.stateKey, "forbidden");
      assert.ok(approveRes.nextStep.length > 0);

      const prepareRes = evaluateActionGuard({ ...adminReady, role }, "prepare");
      assert.equal(prepareRes.allowed, false, `${role} must not prepare transactions`);
      assert.equal(prepareRes.stateKey, "forbidden");
    }

    // AGENT can create a proposal with active grant, but cannot approve, activate policy, or submit transfer
    const agentPropose = evaluateActionGuard(
      { ...adminReady, role: "AGENT" },
      "propose",
      { hasActiveGrant: true }
    );
    assert.equal(agentPropose.allowed, true);

    const agentNoGrant = evaluateActionGuard(
      { ...adminReady, role: "AGENT" },
      "propose",
      { hasActiveGrant: false }
    );
    assert.equal(agentNoGrant.allowed, false);
    assert.equal(agentNoGrant.stateKey, "forbidden");

    for (const op of [
      "approve",
      "activate",
      "pause",
      "prepare",
      "reclaim",
    ] as const) {
      const res = evaluateActionGuard({ ...adminReady, role: "AGENT" }, op);
      assert.equal(res.allowed, false, `AGENT must be suppressed for ${op}`);
      assert.equal(res.stateKey, "forbidden");
      assert.ok(res.nextStep.length > 10);
    }

    // OPERATOR can prepare and create intents, but cannot run ADMIN-only operations
    assert.equal(evaluateActionGuard({ ...adminReady, role: "OPERATOR" }, "createIntent").allowed, true);
    assert.equal(evaluateActionGuard({ ...adminReady, role: "OPERATOR" }, "prepare").allowed, true);
    assert.equal(evaluateActionGuard({ ...adminReady, role: "OPERATOR" }, "approve").allowed, false);
    assert.equal(evaluateActionGuard({ ...adminReady, role: "OPERATOR" }, "activate").allowed, false);
    assert.equal(evaluateActionGuard({ ...adminReady, role: "OPERATOR" }, "pause").allowed, false);
    assert.equal(evaluateActionGuard({ ...adminReady, role: "OPERATOR" }, "delegate").allowed, false);

    // Beneficiary check required for recovery actions
    assert.equal(
      evaluateActionGuard(adminReady, "reclaim", { isBeneficiaryWallet: false, expectedNetwork: "eip155:11155111" }).allowed,
      false
    );
    assert.equal(canRoleSatisfyPermission("AUDITOR", OPERATION_PERMISSION.audit), true);
  });

  test("suppresses wallet, network, pause, quote-expiry, and unknown-submission states with safe next step", () => {
    const disconnected = evaluateActionGuard(
      { ...adminReady, walletConnected: false },
      "approve"
    );
    assert.equal(disconnected.allowed, false);
    assert.equal(disconnected.stateKey, "disconnected");
    assert.equal(disconnected.reason, SCREEN_STATES.disconnected);
    assert.ok(disconnected.nextStep.toLowerCase().includes("connect"));

    const wrongNet = evaluateActionGuard(
      { ...adminReady, activeNetwork: "eip155:11155111" },
      "prepare",
      { expectedNetwork: "stellar:testnet" }
    );
    assert.equal(wrongNet.allowed, false);
    assert.equal(wrongNet.stateKey, "network");
    assert.ok(wrongNet.nextStep.includes("stellar:testnet"));

    const pausedSpend = evaluateActionGuard(
      { ...adminReady, treasuryPaused: true },
      "createIntent"
    );
    assert.equal(pausedSpend.allowed, false);
    assert.equal(pausedSpend.errorCode, "STATE_CONFLICT");

    // Recovery reclaim remains allowed even while treasury is paused
    const pausedReclaim = evaluateActionGuard(
      { ...adminReady, treasuryPaused: true, activeNetwork: "eip155:11155111" },
      "reclaim",
      { bypassPause: true, expectedNetwork: "eip155:11155111", isBeneficiaryWallet: true }
    );
    assert.equal(pausedReclaim.allowed, true);

    const expiredQuote = evaluateActionGuard(adminReady, "createIntent", {
      requiresFreshQuote: true,
      quoteExpiresAt: "2026-12-18T11:59:00Z",
    });
    assert.equal(expiredQuote.allowed, false);
    assert.equal(expiredQuote.stateKey, "expired");
    assert.equal(expiredQuote.errorCode, "STALE_QUOTE");

    const unknownSub = evaluateActionGuard(adminReady, "submit", {
      hasUnknownSubmission: true,
    });
    assert.equal(unknownSub.allowed, false);
    assert.equal(unknownSub.stateKey, "unknown");
    assert.ok(unknownSub.nextStep.includes("Do not sign a replacement"));
  });

  test("enforces canonical copy-deck strings, Rules order, dust detection, and return path sanitization", async () => {
    const requiredKeys: (keyof typeof SCREEN_STATES)[] = [
      "loading",
      "empty",
      "error",
      "stale",
      "partial",
      "forbidden",
      "disconnected",
      "network",
      "unknown",
      "rejected",
      "expired",
    ];
    for (const key of requiredKeys) {
      assert.ok(SCREEN_STATES[key].length > 5, `Missing screen state copy for ${key}`);
    }
    assert.equal(
      SCREEN_STATES.unknown,
      "Submission unresolved. Do not send again."
    );
    assert.equal(EMPTY_STATE_COPY.approvals, "No requests need your approval.");
    assert.equal(TOAST_COPY.saved, "Preferences saved.");
    assert.equal(TIMELINE_LABELS.RECOVERABLE, "Retry or reclaim");
    assert.equal(ERRORS_BY_CODE.INVALID_AMOUNT.http, 422);

    assert.equal(isCanonicalAmount("10000000"), true);
    assert.equal(isCanonicalAmount("-10"), false);
    assert.equal(isCanonicalAmount("010"), false);
    assert.equal(hasSeventhDigitDust("1000000"), false);
    assert.equal(hasSeventhDigitDust("1000001"), true);
    assert.equal(formatAtomicAmount("10000000", 7), "1.0000000");

    assert.equal(isValidAddress(FIXTURE_IDS.stellarAdmin), true);
    assert.equal(isValidAddress(FIXTURE_IDS.sepoliaBeneficiary), true);
    assert.equal(isValidAddress("invalid-address"), false);
    assert.equal(isValidHash(FIXTURE_IDS.zeroHash), true);
    assert.equal(isValidHash("0x1234"), false);

    assert.equal(sanitizeReturnPath("/app/policies"), "/app/policies");
    assert.equal(sanitizeReturnPath("https://evil.example/app"), "/app");
    assert.equal(sanitizeReturnPath("//evil.example/app"), "/app");
    assert.equal(sanitizeReturnPath("javascript:alert(1)"), "/app");

    const state = createInitialWorkspaceState();
    const activeRules = state.policies[0].rules;
    const validRules = validateRulesOrder(activeRules);
    assert.equal(validRules.valid, true);
    assert.deepEqual(Object.keys(activeRules), [
      "start",
      "end",
      "asset",
      "routes",
      "beneficiaries",
      "actions",
      "perIntent",
      "daily",
      "exposure",
      "feeCap",
      "nativeCap",
      "minimum",
      "threshold",
      "approvers",
    ]);

    const invalidRules = validateRulesOrder({ ...activeRules, daily: "100", perIntent: "200" });
    assert.equal(invalidRules.valid, false);
    assert.ok(invalidRules.errors.some((e) => e.includes("perIntent must not exceed daily.")));

    const snapshot = buildReportSnapshot(state);
    assert.equal(snapshot.asOf, state.lastObservedAt);
    assert.ok(snapshot.ledger.length >= 3);
    assert.ok(snapshot.audit.length >= 2);
    assert.equal(snapshot.next, "END");
    const failedLoad = { ...state, load: { status: "ready" as const, failed: ["ledger"], forbidden: [] } };
    assert.equal(buildReportSnapshot(failedLoad).next, "INCOMPLETE");

    const pages: Record<string, { items: number[]; next: string }> = {
      start: { items: [1, 2], next: "c1" },
      c1: { items: [3], next: "END" },
    };
    const all = await allPages(async (cursor) => pages[cursor ?? "start"]);
    assert.deepEqual(all.items, [1, 2, 3]);
    await assert.rejects(allPages(async () => ({ items: [], next: "stuck" })));
  });

  test("E08-B web sources forbid eval, Function, and dangerouslySetInnerHTML", () => {
    for (const rel of [
      "src/client.ts",
      "src/timeline.tsx",
      "src/controls.tsx",
    ]) {
      const code = fs.readFileSync(path.join(WEB_DIR, rel), "utf8");
      assert.equal(code.includes("dangerouslySetInnerHTML"), false, `${rel} uses dangerouslySetInnerHTML`);
      assert.equal(/\beval\s*\(/.test(code), false, `${rel} uses eval()`);
      assert.equal(/\bnew\s+Function\b/.test(code), false, `${rel} uses new Function()`);
    }
  });
});

describe("F08 permission-aware navigation, state notices, LOCAL labels, responsive CSS (source level)", () => {
  const read = (rel: string) => fs.readFileSync(path.join(WEB_DIR, rel), "utf8");

  test("app shell filters nav by role and keeps denied-access notice", () => {
    const shell = read("src/ui/app-shell.tsx");
    assert.match(shell, /APP_NAV_GROUPS/);
    assert.match(shell, /state\.role/);
    assert.match(shell, /canRoleSatisfyPermission|OPERATION_PERMISSION|ROUTE_PERMISSION|NAV_ROLES/, "nav must derive visibility from a role/permission map");
    assert.match(shell, /GuardedNotice/);
    assert.match(shell, /aria-current/);
  });

  test("role permission model: PUBLIC cannot satisfy mutation permissions that ADMIN can", () => {
    const perms = Object.values(OPERATION_PERMISSION) as string[];
    assert.ok(perms.length > 0);
    const mutating = perms.find((p) => canRoleSatisfyPermission("ADMIN" as never, p as never) && !canRoleSatisfyPermission("PUBLIC" as never, p as never));
    assert.ok(mutating, "expected at least one permission ADMIN holds and PUBLIC lacks");
  });

  test("StatusNotice is exported with stale, denied, interrupted and recovery kinds and canonical copy", () => {
    const prim = read("src/ui/primitives.tsx");
    assert.match(prim, /export function StatusNotice/);
    for (const kind of ["stale", "denied", "interrupted", "recovery"]) {
      assert.match(prim, new RegExp(`["']${kind}["']`), `StatusNotice kind ${kind}`);
    }
    assert.match(prim, /Checking the original transaction/);
  });

  test("F08 views import StatusNotice and keep fixtures labeled LOCAL", () => {
    for (const v of ["overview", "accounts", "treasuries", "transfers", "policies", "agents", "settings"]) {
      const code = read(`src/ui/views/${v}.tsx`);
      assert.match(code, /StatusNotice/, `${v}.tsx must use StatusNotice`);
    }
    assert.match(read("src/ui/app-shell.tsx"), /Fixture workspace/);
    assert.match(read("src/ui/views/transfers.tsx"), /LOCAL/);
  });

  test("CSS has responsive rules covering 360/390/768/1024/1440 px bands", () => {
    const css = fs.readFileSync(path.join(WEB_DIR, "app/orbitra-ui.css"), "utf8");
    const bps = [...css.matchAll(/@media\s*\(\s*(?:max|min)-width:\s*(\d+)px/g)].map((m) => Number(m[1]));
    assert.ok(bps.some((b) => b <= 480), "needs a <=480px (360/390) rule");
    assert.ok(bps.some((b) => b >= 700 && b <= 900), "needs a tablet (768) rule");
    assert.ok(bps.some((b) => b >= 1000 && b <= 1200), "needs a 1024 rule");
    assert.ok(bps.some((b) => b >= 1300), "needs a 1440 rule or min-width wide layout");
  });
});

describe("BROWSER-UI-14..BROWSER-UI-28 rendered Next.js private routes verification", () => {
  let serverProc: ChildProcess | null = null;
  let baseUrl = "";
  const serverLogs: string[] = [];

  before(async () => {
    const buildIdPath = path.join(WEB_DIR, ".next/BUILD_ID");
    assert.ok(
      fs.existsSync(buildIdPath),
      "Next.js production build (.next/BUILD_ID) must exist before running E08-B.spec.ts"
    );

    const port = await getFreePort();
    baseUrl = `http://127.0.0.1:${port}`;
    const nextBin = path.join(WEB_DIR, "node_modules/next/dist/bin/next");

    serverProc = spawn(
      process.execPath,
      [nextBin, "start", "-H", "127.0.0.1", "-p", String(port)],
      {
        cwd: WEB_DIR,
        env: {
          ...process.env,
          ORBITRA_MODE: "LOCAL",
          ORBITRA_ORIGIN: baseUrl,
          NEXT_PUBLIC_ORBITRA_MODE: "LOCAL",
        },
        stdio: ["ignore", "pipe", "pipe"],
      }
    );

    serverProc.stdout?.on("data", (chunk: Buffer) => {
      serverLogs.push(chunk.toString("utf8"));
    });
    serverProc.stderr?.on("data", (chunk: Buffer) => {
      serverLogs.push(chunk.toString("utf8"));
    });

    const deadline = Date.now() + 20000;
    let ready = false;
    while (Date.now() < deadline) {
      if (serverProc.exitCode !== null) {
        throw new Error(`Next.js server exited early (${serverProc.exitCode}): ${serverLogs.join("")}`);
      }
      try {
        const res = await fetch(`${baseUrl}/app`, { signal: AbortSignal.timeout(1500) });
        if (res.status === 200) {
          ready = true;
          break;
        }
      } catch {
        await new Promise((r) => setTimeout(r, 250));
      }
    }
    assert.ok(ready, `Timed out waiting for Next.js server at ${baseUrl}: ${serverLogs.join("")}`);
  });

  after(async () => {
    await stopChildProcess(serverProc);
  });

  test("all 15 private /app/** routes render HTTP 200 with noindex metadata, ordered regions, controls, and truthful local proof handling", async () => {
    const forbiddenExplorerHosts = [
      "stellar.expert",
      "etherscan.io",
      "layerzeroscan.com",
      "axelarscan.io",
    ];

    for (const spec of PRIVATE_ROUTE_SPECS) {
      const response = await fetch(`${baseUrl}${spec.route}`, {
        signal: AbortSignal.timeout(5000),
      });
      assert.equal(
        response.status,
        200,
        `${spec.id} (${spec.route}) expected HTTP 200, got ${response.status}`
      );
      const html = await response.text();
      const plain = decodeHtmlText(html);

      // Private routes must declare noindex, nofollow
      assert.ok(
        html.includes('name="robots" content="noindex, nofollow"') ||
          html.includes("noindex"),
        `${spec.id} must declare noindex robots metadata`
      );

      // Exact title and description from sitemap.yaml
      assert.ok(
        decodeHtmlText(html.match(/<title>(.*?)<\/title>/i)?.[1] ?? "") === spec.title,
        `${spec.id} missing exact title "${spec.title}"`
      );
      assert.ok(
        html.includes(`content="${spec.description}"`),
        `${spec.id} missing exact description "${spec.description}"`
      );

      // Single <h1> matching copy-deck
      const h1Matches = html.match(/<h1\b[^>]*>([\s\S]*?)<\/h1>/gi) ?? [];
      assert.equal(h1Matches.length, 1, `${spec.id} must have exactly one <h1>`);
      assert.equal(decodeHtmlText(h1Matches[0]), spec.h1, `${spec.id} <h1> mismatch`);
      assert.ok(plain.includes(spec.lead), `${spec.id} missing lead "${spec.lead}"`);

      // Ordered regions in document order
      let prevIdx = -1;
      for (const region of spec.orderedRegions) {
        const idx = plain.indexOf(region, prevIdx + 1);
        assert.ok(
          idx > prevIdx,
          `${spec.id} region "${region}" missing or out of order (after ${prevIdx})`
        );
        prevIdx = idx;
      }

      // Required controls rendered
      for (const control of spec.requiredControls) {
        assert.ok(plain.includes(control), `${spec.id} missing control "${control}"`);
      }

      // T-029 / INV-029: Omit external explorer links in LOCAL mode
      for (const host of forbiddenExplorerHosts) {
        assert.equal(
          html.includes(`href="https://${host}`) || html.includes(`href="http://${host}`),
          false,
          `${spec.id} must omit unverified external proof links (${host})`
        );
      }
    }

    // UI-19 Policy form field sequence on /app/policies/new (per page-specifications.md)
    const newPolicyPlain = decodeHtmlText(
      await (await fetch(`${baseUrl}/app/policies/new`, { signal: AbortSignal.timeout(5000) })).text()
    );
    const newPolicyLabels = [
      "Policy asset",
      "Permitted route",
      "Allowlisted beneficiary address",
      "Permitted action",
      "Per-intent cap (atomic units)",
      "Daily cap (atomic units)",
      "Lifetime exposure cap (atomic units)",
      "Fee ceiling (atomic units)",
      "Native gas cap (XLM stroops)",
      "Minimum destination receipt (atomic units)",
      "Approval threshold",
      "Approver StrKey(s)",
      "Start time (UTC RFC3339)",
      "End time (UTC RFC3339)",
    ];
    let rulePos = -1;
    for (const label of newPolicyLabels) {
      const idx = newPolicyPlain.indexOf(label, rulePos + 1);
      assert.ok(idx > rulePos, `/app/policies/new field "${label}" missing or out of order`);
      rulePos = idx;
    }
    assert.ok(newPolicyPlain.includes("ORBAX (6 decimals)"), "/app/policies/new must display ORBAX (6 decimals)");

    // UI-23 separates receipt arrival from recoverable destination failure and renders accessible EvidenceTimeline
    const detailHtml = await (
      await fetch(`${baseUrl}/app/transfers/00000000-0000-4000-8000-000000000004`, {
        signal: AbortSignal.timeout(5000),
      })
    ).text();
    const detailPlain = decodeHtmlText(detailHtml);
    assert.ok(detailPlain.includes("Funds received"), "UI-23 timeline must render destination receipt label");
    assert.ok(detailPlain.includes("Deposit failed"), "UI-23 timeline must render action failure label");
    assert.ok(detailPlain.includes("Retry or reclaim"), "UI-23 timeline must render recoverable label");
    assert.ok(detailPlain.includes("2026-12-18T12:00:00Z"), "EvidenceTimeline must display ISO-8601 UTC timestamp");
    assert.ok(
      detailHtml.includes('aria-label="Retry or reclaim (RECOVERABLE), 2026-12-18T12:00:00Z, eip155:11155111"'),
      "EvidenceTimeline list items require descriptive aria-label with state, UTC, and chain"
    );
    assert.ok(detailPlain.includes("No published testnet proof yet."));

    // Unknown intent detail displays safe navigation without crashing
    const unknownDetailRes = await fetch(`${baseUrl}/app/transfers/nonexistent-intent`, {
      signal: AbortSignal.timeout(5000),
    });
    assert.equal(unknownDetailRes.status, 200);
    const unknownDetailPlain = decodeHtmlText(await unknownDetailRes.text());
    assert.ok(unknownDetailPlain.includes("Back to transfers"));

    // Public share verification route (/verify/[receiptId]) renders cleanly with noindex and no-referrer
    const verifyPath = "/verify/00000000-0000-4000-8000-000000000001";
    const verifyRes = await fetch(`${baseUrl}${verifyPath}`, {
      signal: AbortSignal.timeout(5000),
    });
    assert.equal(verifyRes.status, 200);
    const verifyHtml = await verifyRes.text();
    assert.ok(verifyHtml.includes("noindex"), "/verify/[receiptId] must set noindex");
    assert.ok(verifyHtml.includes("no-referrer"), "/verify/[receiptId] must set no-referrer");
  });
});

describe("F08 SET-07 treasury isolation (source level)", () => {
  const read = (rel: string) => fs.readFileSync(path.join(WEB_DIR, rel), "utf8");

  test("every F08 list view scopes fixtures by activeTreasuryId", () => {
    const scoped: Record<string, RegExp[]> = {
      "accounts.tsx": [/a\.treasuryId === state\.activeTreasuryId/, /b\.observation\.treasuryId === state\.activeTreasuryId/],
      "overview.tsx": [/b\.observation\.treasuryId === state\.activeTreasuryId/, /i\.intent\.treasuryId === state\.activeTreasuryId/],
      "transfers.tsx": [/i\.intent\.treasuryId === state\.activeTreasuryId/],
      "agents.tsx": [/d\.treasuryId === state\.activeTreasuryId/, /p\.treasuryId === state\.activeTreasuryId/],
      "policies.tsx": [/p\.treasuryId === state\.activeTreasuryId/],
      "treasuries.tsx": [/a\.treasuryId === state\.activeTreasuryId/],
      "transfer-form.tsx": [/a\.treasuryId === state\.activeTreasuryId && a\.enabled/, /p\.treasuryId === state\.activeTreasuryId && p\.state === "ACTIVE"/],
      "transfer-detail.tsx": [/i\.intent\.treasuryId === state\.activeTreasuryId/, /a\.treasuryId === state\.activeTreasuryId/],
    };
    for (const [file, res] of Object.entries(scoped)) {
      const src = read(`src/ui/views/${file}`);
      for (const re of res) assert.match(src, re, `${file} must filter by active treasury`);
    }
    const tfSrc = read("src/ui/views/transfer-form.tsx");
    assert.doesNotMatch(tfSrc, /\?\?\s*state\.accounts\[0\]/);
    assert.doesNotMatch(tfSrc, /\?\?\s*state\.policies\[0\]/);
  });

  test("agent proposal rejects a source account outside the active treasury", () => {
    const src = read("src/ui/views/agents.tsx");
    assert.match(src, /accountInTreasury/);
    assert.match(src, /a\.treasuryId === state\.activeTreasuryId && a\.enabled/);
    assert.match(src, /!accountInTreasury \|\| !beneficiary\.trim\(\)/, "Generate proposal must stay disabled for a foreign account");
  });
});

describe("A81 settlement lab and replay (REL-01..03)", async () => {
  const ts = (await import("typescript")).default;
  const src = fs.readFileSync(path.join(REPO_ROOT, "apps/web/src/ui/demo/replay.tsx"), "utf8");
  const body = src.slice(src.indexOf("// LAB-ENGINE-BEGIN"), src.indexOf("// LAB-ENGINE-END"));
  const js = ts.transpileModule(body, { compilerOptions: { module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ES2022 } }).outputText;
  const E = await import(`data:text/javascript;charset=utf-8,${encodeURIComponent(js)}`);
  const rec = { recordId: "r", specDigest: "d", routeVersion: "v1", policyVersion: "1", sourceGross: "10000000", actualFee: "5000", actualCredit: "995000", status: "COMPLETED" };
  const pins = { specDigest: "d", routeVersion: "v1", policyVersion: "1" };

  test("REL-01 role switch, named cases, reset, no signing", () => {
    let s = E.labReset();
    for (const id of E.LAB_CASE_IDS) s = E.labRun(s, id);
    assert.equal(s.runs.length, 14);
    assert.ok(s.runs.every((r: { signingCalls: number; label: string }) => r.signingCalls === 0 && r.label === "SIMULATED"));
    s = E.labRun(E.labSwitchRole(E.labReset(), "AGENT"), "happy");
    assert.equal(s.runs[0].reasonCode, "ROLE_FORBIDDEN");
    assert.equal(s.runs[0].holdMade, false);
    assert.deepEqual(E.labReset("AUDITOR"), { seed: E.LAB_SEED, role: "AUDITOR", runs: [] });
    assert.deepEqual(E.labRun(E.labReset(), "happy"), E.labRun(E.labReset(), "happy"));
  });

  test("REL-02 replay pins, refuses altered revision, never emits live", () => {
    const ok = E.replayHistorical(rec, pins);
    assert.deepEqual([ok.label, ok.parity, ok.recomputedCredit, ok.liveOutput], ["HISTORICAL", "MATCH", "995000", null]);
    const bad = E.replayHistorical(rec, { ...pins, policyVersion: "2" });
    assert.deepEqual([bad.label, bad.parity, bad.reasonCode], ["SIMULATED", "REFUSED", "REVISION_MISMATCH"]);
    assert.equal(E.replayHistorical({ ...rec, actualCredit: "994999" }, pins).parity, "MISMATCH");
  });

  test("REL-03 injected failures give precise domain results", () => {
    const run = (id: string) => E.labRun(E.labReset(), id).runs[0];
    assert.deepEqual([run("stale-quote").outcome, run("stale-quote").reasonCode, run("stale-quote").holdMade], ["REJECTED", "QUOTE_EXPIRED", false]);
    assert.deepEqual([run("lost-response").outcome, run("lost-response").resubmitAllowed], ["UNKNOWN", false]);
    assert.equal(run("provider-lag").outcome, "PENDING");
    assert.equal(run("provider-outage").reasonCode, "PROVIDER_UNAVAILABLE");
    assert.equal(run("failed-action").outcome, "RECOVERABLE");
    assert.equal(run("capacity-failure").reasonCode, "ACTION_CAPACITY_EXCEEDED");
    for (const [id, outcome, reason] of [
      ["altered-recipient", "REJECTED", "RECIPIENT_NOT_ALLOWED"],
      ["duplicate-dispatch", "REJECTED", "REPLAY"],
      ["revoked-agent", "REJECTED", "GRANT_REVOKED"],
      ["stale-oracle", "UNKNOWN", "PRICE_UNKNOWN"],
      ["role-denial", "REJECTED", "ROLE_FORBIDDEN"],
      ["partial-legs", "RECOVERABLE", "LEG_REJECTED"],
    ]) assert.deepEqual([run(id).outcome, run(id).reasonCode], [outcome, reason]);
    assert.ok(E.LAB_CASE_IDS.every((id: string) => run(id).matchesExpected));
  });

  test("lab engine is isolated from signing, wallet and network code", () => {
    assert.ok(!/wallet|fetch\(|sign[A-Z(]/i.test(body.replace(/signingCalls/g, "")));
    assert.match(fs.readFileSync(path.join(WEB_DIR, "src/ui/demo/preview.tsx"), "utf8"), /<SettlementLab/);
  });
});

describe("pending signing request on identity change", () => {
  test("is dropped only when the wallet that had to sign it is swapped out", async () => {
    const { signerReplaced } = await import("../../apps/web/src/client.ts");
    const prepared = { signer: "GSIGNER" };
    assert.equal(signerReplaced(prepared, "GSIGNER", "GOTHER"), true);
    assert.equal(signerReplaced(prepared, "GSIGNER", "GSIGNER"), false);
    // Switching to the required signer keeps the request.
    assert.equal(signerReplaced(prepared, "GOTHER", "GSIGNER"), false);
    assert.equal(signerReplaced(null, "GSIGNER", "GOTHER"), false);
  });
});
