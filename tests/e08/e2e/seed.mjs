// Synthetic records for one organization, written before the API starts. Labelled E2E; no value here is chain evidence.
import { newKey } from "./test-wallet-stub.mjs";

const uuid = (n) => `00000000-0000-4000-8e2e-${String(n).padStart(12, "0")}`;
const hash = (n) => `0x${n.toString(16).padStart(64, "0")}`;
const CONTRACT_A = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAABSC4";
const CONTRACT_B = "CAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAD2KM";
export const USDC = "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5";
const USDC_SEPOLIA = "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238";
const ROUTE = "cctp-stellar-sepolia-usdc-v1";
export const BENEFICIARY = "0x1212121212121212121212121212121212121212";

export const ACCOUNT = uuid(31);

export function seed(sql) {
  const keys = { admin: newKey(), operator: newKey(), auditor: newKey(), developer: newKey() };
  const org = uuid(1);
  const users = { admin: uuid(11), operator: uuid(12), auditor: uuid(13), developer: uuid(14) };
  const treasury = uuid(21);
  const other = uuid(22);
  const account = ACCOUNT;
  const policy = uuid(41);
  const q = (v) => `'${String(v).replaceAll("'", "''")}'`;
  const out = [];
  const ins = (table, row) =>
    out.push(`INSERT INTO ${table} (${Object.keys(row).join(",")}) VALUES (${Object.values(row).map((v) => (typeof v === "boolean" || typeof v === "number" ? v : v.raw ?? q(v))).join(",")});`);
  const ago = (interval) => ({ raw: `date_trunc('second', now()) - interval '${interval}'` });
  const ahead = (interval) => ({ raw: `date_trunc('second', now()) + interval '${interval}'` });

  ins("orb_organization", { id: org, name: "E2E Synthetic Org", created_at: ago("2 days") });
  for (const [role, id] of Object.entries(users)) {
    ins("orb_user", { id, org_id: org, wallet: keys[role].publicKey(), role: role.toUpperCase(), enabled: true });
  }
  ins("orb_treasury", { id: treasury, org_id: org, name: "E2E Treasury Alpha", contract: CONTRACT_A, epoch: hash(0xe2), paused: false, created_at: ago("2 days") });
  ins("orb_treasury", { id: other, org_id: org, name: "E2E Treasury Beta", contract: CONTRACT_B, epoch: hash(0xe2), paused: false, created_at: ago("1 day") });
  ins("orb_account_binding", { id: account, org_id: org, treasury_id: treasury, network: "stellar:testnet", address: keys.operator.publicKey(), verified_at: ago("1 day"), enabled: true });
  const iso = (ms) => new Date(Date.now() + ms).toISOString().replace(/\.\d{3}Z$/, "Z");
  ins("orb_policy_version", {
    id: policy, org_id: org, treasury_id: treasury, version: 1, digest: hash(0x41), state: "ACTIVE",
    rules: JSON.stringify({
      start: iso(-864e5), end: iso(6 * 864e5), asset: USDC, routes: [ROUTE], beneficiaries: [BENEFICIARY],
      actions: ["REFERENCE_DEPOSIT"], perIntent: "987654321", daily: "1987654321", exposure: "2987654321", feeCap: "100000",
      nativeCap: "5000000", minimum: "990000", threshold: 1, approvers: [keys.admin.publicKey()],
    }),
  });
  // Observed an hour ago, so the API marks it stale.
  ins("orb_balance_observation", { id: uuid(51), org_id: org, treasury_id: treasury, account_id: account, asset: USDC, height: 1000, block_hash: hash(0x51), observed: "500000000", observed_at: ago("1 hour") });

  const intents = {};
  const statuses = ["AWAITING_APPROVAL", "SUBMISSION_UNKNOWN", "COMPLETED", "COMPLETED", "ACTION_FAILED"];
  const names = ["awaiting", "unknown", "completed", "completedNoReceipt", "failed"];
  statuses.forEach((status, i) => {
    const n = i + 1;
    const id = uuid(100 + n);
    intents[names[i]] = id;
    ins("orb_quote", {
      id: uuid(200 + n), org_id: org, treasury_id: treasury, account_id: account, route: ROUTE, asset: USDC, gross: "20000000",
      beneficiary: BENEFICIARY, action: "REFERENCE_DEPOSIT", destination_asset: USDC_SEPOLIA, fee: "10000", fee_cap: "100000",
      native_asset: "stellar:testnet/native/XLM", native_cap: "5000000", minimum: "990000", expires_at: ahead("1 hour"), snapshot: hash(0x200 + n),
    });
    ins("orb_intent", {
      id, org_id: org, treasury_id: treasury, quote_id: uuid(200 + n), policy_id: policy, proposer_id: users.operator,
      nonce: hash(0x300 + n), digest: hash(0x400 + n), deadline: ahead("1 hour"), status, revision: 1,
    });
    ins("orb_transition", {
      id: uuid(500 + n), org_id: org, subject_id: id, machine: "proposal", prior: "DRAFT", next: "AWAITING_APPROVAL", actor: "ENGINE",
      type: "orbitra.proposal.evaluated.v1", revision: 1, evidence_id: hash(0x500 + n), attempt: 1, effective_at: ago("2 hours"), observed_at: ago("2 hours"),
    });
    if (names[i] === "completed" || names[i] === "failed") {
      ins("orb_chain_transaction", {
        id: uuid(600 + n), org_id: org, network: "eip155:11155111", tx_hash: hash(0x600 + n), height: 2000 + n, block_hash: hash(0x700 + n),
        result: "CONFIRMED", fee_asset: "eip155:11155111/native/ETH", fee: "0", observed_at: ago("30 hours"),
      });
      ins("orb_provider_message", { id: uuid(700 + n), org_id: org, intent_id: id, route: ROUTE, source_tx_id: uuid(600 + n), message_key: hash(0x800 + n), payload_hash: hash(0x900 + n), outcome: "CONFIRMED" });
      ins("orb_receipt", { id: uuid(800 + n), org_id: org, intent_id: id, message_id: uuid(700 + n), tx_id: uuid(600 + n), asset: USDC_SEPOLIA, actual: "1990000", fee: "10000", beneficiary: BENEFICIARY, observed_at: ago("30 hours") });
    }
    if (names[i] === "failed") {
      ins("orb_recovery_claim", { id: uuid(900 + n), org_id: org, receipt_id: uuid(800 + n), beneficiary: BENEFICIARY, asset: USDC_SEPOLIA, funded: "1990000", remaining: "1990000", state: "RECOVERABLE" });
    }
  });
  ins("orb_ledger_entry", { id: uuid(61), org_id: org, treasury_id: treasury, asset: USDC, debit: "free", credit: "opening", amount: "500000000", evidence_id: hash(0x61), posting_key: hash(0x62), occurred_at: ago("1 day") });
  sql(out.join("\n"));
  return { org, users, keys, treasury, other, intents };
}
