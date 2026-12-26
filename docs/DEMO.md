# Tallyrail Demo Guide

This guide walks through the ten workflows Tallyrail demonstrates on Stellar Testnet and Ethereum Sepolia. It is written so a reader can inspect every claim without funded accounts.

## Start here (no wallet required)

- [Open the interactive demo](https://orbitra.zerovant-labs.tech/demo): inspect the recorded transaction hashes, then use the settlement replay to see success and recovery. Replay scenarios are synthetic fixtures; only the separately labelled historical records are testnet evidence.
- [Explore the public testnet app](https://orbitra.zerovant-labs.tech/app) and [service status](https://orbitra.zerovant-labs.tech/status). Wallet-gated writes require authorized, funded testnet identities.
- For a short review, compare [L03](#5-successful-outbound-usdc-settlement-l03) with [L04](#7-recoverable-destination-action-and-authorized-reclaim-l04), then inspect the [policy example](TREASURY_POLICIES.md#example-configuration) and [route matrix](SUPPORTED_ROUTES.md).

Merged into `main` (PR 42); not verified on the public app. A newer CLI-driven CCTP round trip is recorded in [cctp-live.md](../evidence/e01/testnet/cctp-live.md).


- `/judge`: Quick Preview. No wallet and no network writes. A guided invoice journey (cap denial, two approvals, capacity rejection, retry or reclaim, replay refusal), all labeled SIMULATED, plus a historical panel with the real L03 and L04 hashes.
- `/verify`: a single testnet transaction lookup and an offline integrity check of an uploaded receipt bundle. Neither proves issuer, intent or final credit.
- Not deployed yet: `/judge` also replays a recorded rejection and reclaim, and `/verify?hash=` adds a [settlement receipt](SETTLEMENT_RECEIPT.md) for a Stellar burn.

Verify the archived evidence structure from a checkout (Node.js, no wallet or RPC needed):

```bash
node scripts/verify-evidence.mjs
```

This validates the stored evidence, not a fresh on-chain execution or independent browser-wallet acceptance test.

## Recorded walkthrough preview

Walkthrough (`2:45`, 1080p, light theme, machine voice and `.srt` captions), recorded 2026-12-24 from a local build in testnet mode: the policy preview (simulated), the signed-in workspace, then recorded testnet transfers, a reclaim, and the explorers.

<p align="center">
<a href="assets/demo/Orbitra-Product-Demo.mp4" title="Open full 1080p narrated demo video">
  <img src="assets/demo/orbitra-demo-preview.gif" alt="Tallyrail product demo animated preview" width="100%">
</a>
</p>

- **Narrated video (`2:45`, 1080p MP4):** [assets/demo/Orbitra-Product-Demo.mp4](assets/demo/Orbitra-Product-Demo.mp4) ([direct raw download](https://github.com/Zerovant-Labs/orbitra/raw/main/docs/assets/demo/Orbitra-Product-Demo.mp4))
- **Subtitles (`.srt`):** [assets/demo/Orbitra-Product-Demo.srt](assets/demo/Orbitra-Product-Demo.srt)

Full Orbit demo (`2:46`, 1080p, dark theme, machine voice, burned-in and `.srt` captions), recorded 2026-12-26 on local testnet instances. Signed-in screens show real testnet records, signed in with a scripted wallet; the policy walkthrough is simulated; the settlement case is a recorded replay.

- **Full Orbit MP4:** [assets/demo/Orbitra-Full-Orbit-Demo.mp4](assets/demo/Orbitra-Full-Orbit-Demo.mp4) ([direct raw download](https://github.com/Zerovant-Labs/orbitra/raw/main/docs/assets/demo/Orbitra-Full-Orbit-Demo.mp4))
- **Subtitles (`.srt`):** [assets/demo/Orbitra-Full-Orbit-Demo.srt](assets/demo/Orbitra-Full-Orbit-Demo.srt)

For the short click-by-click version see the [walkthrough](demo/demo-script.md).

## Read this first: how the live proofs were produced

- The live transactions below are `HISTORICAL R2.1`. The operator ran them with harness scripts, the `stellar` CLI and `forge`/RPC calls using funded testnet identities held by the operator.
- Results are recorded in `evidence/lead/live/L01.json` through `L08.json` (each has `result`, `commit`, `specDigest`, `txHashes`, and `limitations`).
- Readers can **inspect** the evidence and explorer links. Re-executing a flow needs funded Stellar Testnet and Sepolia identities plus `CONFIRM_LIVE_TESTNET=1`; see `scripts/testnet/README.md`.
- Everything is testnet only, with test assets. Tallyrail is not audited (see [LIMITATIONS.md](LIMITATIONS.md)).
- The public app is at https://orbitra.zerovant-labs.tech (`ORBITRA_MODE=TESTNET`).

Legend for the "Surface" lines: **UI** = a page exists in `apps/web`; **API** = an `/api/v1` operation exists in `spec/openapi.yaml`; **Script** = operator harness or direct contract call (`stellar` CLI, `forge`, scripts under `scripts/testnet/`).

## Quick inspection commands

```bash
# Evidence records (no network needed)
ls evidence/lead/live/
python3 -c "import json;d=json.load(open('evidence/lead/live/L03.json'));print(d['result'],d['txHashes'])"

# Read-only public API checks
curl -s https://orbitra.zerovant-labs.tech/healthz
curl -s https://orbitra.zerovant-labs.tech/api/v1/routes
```

Offline structural checks that exist in the repo: `bash scripts/verify-handoff.sh`, `ORBITRA_MODE=TESTNET bash scripts/release-check.sh` (see [TESTING.md](TESTING.md)). Run them only if you have the toolchain installed; they are not required to follow this guide.

## 1. Treasury setup or access

- Surface: **UI** `/app/onboarding`, `/app/treasuries`, `/app/accounts`; **API** `POST/GET /api/v1/treasuries`, `/accounts`, `/api/v1/auth/challenge` and `/auth/verify`.
- Login is a Stellar SEP-10 wallet signature; mutation calls need a signed session cookie.
- The configured testnet treasury is the Soroban `TreasuryPolicy` contract [`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`](https://stellar.expert/explorer/testnet/contract/CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ).
- Visitors without a wallet role can still open the public pages (`/`, `/integrations`, `/status`, `/demo`, `/docs`) and read `GET /api/v1/routes`.
- Evidence: `L01` (policy upgrade and multi-rail wiring): `set_rails` [`e78ed10b...`](https://stellar.expert/explorer/testnet/tx/e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2), upgrade [`f3cd5955...`](https://stellar.expert/explorer/testnet/tx/f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2). Limitation recorded in L01: governance is a single test admin key.

## 2. Policy creation or inspection

- Surface: **UI** `/app/policies`, `/app/policies/new` (fields: asset, beneficiary, route, action, per-intent cap, daily cap, lifetime exposure cap, fee ceiling, native gas cap, minimum receipt, approval threshold, approver, start/end). **API** `GET/POST .../policies`, `.../simulate`, `.../activate`, `.../revoke`. **Script/contract** `activate`, `revoke`, `set_pause` on the policy contract.
- Inspect the active policy on chain by simulating the read-only `policy(version)` entrypoint with the `stellar` CLI against the contract above, or through `GET /api/v1/treasuries/{treasuryId}/policies/{policyId}`.
- Field semantics are in [TREASURY_POLICIES.md](TREASURY_POLICIES.md).

## 3. Settlement intent creation

- Surface: **UI** `/app/transfers/new` (route, amount, quote and expiry, evaluation); **API** `POST /api/v1/quotes`, `POST .../intents`, `POST /api/v1/intents/{intentId}/evaluate`.
- The intent is bound to chain, route, asset, amount, beneficiary, action, policy version, fee ceilings, nonce and deadline; changing any field changes the digest (`ORBITRA/INTENT/1`).
- Outbound amounts must satisfy `gross % 10 == 0` on CCTP and OFT routes (7 to 6 decimal conversion); dust is rejected before dispatch.

## 4. Required approvals

- Surface: **UI** `/app/approvals`; **API** `POST /api/v1/intents/{intentId}/approvals`; **Script/contract** `approve` on the policy contract.
- Approvers must be policy approvers, cannot be the proposer, and approve the exact intent digest. The approval threshold must be met before `reserve`/`dispatch` succeeds. Agents propose only; a human approves.

## 5. Successful outbound USDC settlement (L03)

- Surface: **UI** `/app/transfers/[intentId]` shows the timeline; execution steps beyond approval were run by **Script** / direct CLI calls. The current `stellar-verify.sh` and `sepolia-verify.sh` cover deployment and readback, not transfers.
- Route `cctp-stellar-sepolia-usdc-v1`, `1.0000000 USDC`, final status `COMPLETED`:
  1. Stellar dispatch [`fb38c032...`](https://stellar.expert/explorer/testnet/tx/fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a)
  2. Sepolia `receiveCctp` [`0x700ccea5...`](https://sepolia.etherscan.io/tx/0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e)
  3. `execute` (ReferenceDeposit credit) [`0x91659b13...`](https://sepolia.etherscan.io/tx/0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1)
  4. Beneficiary `withdraw` [`0x32b56805...`](https://sepolia.etherscan.io/tx/0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f)
- Evidence file: `evidence/lead/live/L03.json`. Bridge delivery (step 2) is not completion; completion requires the business action (steps 3 and 4).

## 6. Policy rejection

- Surface: **API** `POST .../policies/{policyId}/simulate` and `POST /api/v1/intents/{intentId}/evaluate` return denials; **Script** for the on-chain proofs.
- `L05` read-only Soroban simulations (`--send=no`, nothing broadcast) against active `Policy(4)` at ledger `6317915`:
  - `approve(gross=40000001)` fails with `Contract, #6` (Amount, dust)
  - `approve(minimum=50000 < 100000)` fails with `Contract, #7` (Budget)
  - `reserve(gross=40000000)` without approval fails with `Contract, #8` (Approval)
- **Not covered:** none of these exercises the `per_intent` cap.
- Paired L1 reverts on Sepolia (`status 0x0`): duplicate `OrbitraVault.receiveCctp` [`0x65dab2fb...`](https://sepolia.etherscan.io/tx/0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4) and non-endpoint `OrbitraTestOFT.lzReceive` [`0xe587f540...`](https://sepolia.etherscan.io/tx/0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299).
- Evidence file: `evidence/lead/live/L05.json`.

## 7. Recoverable destination action and authorized reclaim (L04)

- Surface: **UI** `/app/recovery` (eligible claims); **API** `GET /api/v1/intents/{intentId}/recovery`, `POST .../retry`, `POST .../reclaim`; execution of the live case was by **Script** / direct contract calls from the beneficiary.
- `2.0000000 USDC` over the reference deposit capacity, final status `RECLAIMED`:
  1. Stellar dispatch [`dc643296...`](https://stellar.expert/explorer/testnet/tx/dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7)
  2. Sepolia `receiveCctp` [`0xabd36f18...`](https://sepolia.etherscan.io/tx/0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf)
  3. `execute` rejected, claim becomes `RECOVERABLE` [`0x96386bc5...`](https://sepolia.etherscan.io/tx/0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832)
  4. Beneficiary `reclaim` [`0x11397ba5...`](https://sepolia.etherscan.io/tx/0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc)
- Only the named beneficiary can `execute` or `reclaim`, once. This applies only to outbound CCTP with action `REFERENCE_DEPOSIT`; it is not a reversal of the bridge transfer. Evidence file: `evidence/lead/live/L04.json`. Details: [RECOVERY.md](RECOVERY.md).

## 8. Inbound USDC funding (L02)

- Surface: **UI** `/app/transfers/new` offers route `cctp-sepolia-stellar-usdc-v1` as assisted funding (a linked Sepolia EOA signs); **API** same intent/prepare/submit operations; the live proof was run by **Script**.
- Standard burn [`0x19960848...`](https://sepolia.etherscan.io/tx/0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e) to Stellar `mint_and_forward` [`3667e3b2...`](https://stellar.expert/explorer/testnet/tx/3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc).
- Fast Transfer burn [`0x880219d9...`](https://sepolia.etherscan.io/tx/0x880219d93b6e2f02b3ea83417363349d2df709a2ed7c1b25775e951e34105148) to [`4f3db684...`](https://stellar.expert/explorer/testnet/tx/4f3db6847737caf30be3cddeea7683cfe9f79cd162590cef6da96a4501d51763).
- Inbound is a `TRANSFER` with no vault recovery and does not consume outbound budget counters. Evidence file: `evidence/lead/live/L02.json`.

## 9. LayerZero and Axelar transfers

Both are token `TRANSFER` routes of test tokens (not USDC), Stellar to Sepolia only, with no vault recovery.

- **LayerZero OFT V2 (L06)**, `0.1000000 ORBLZ` (`1000000` Stellar atomic, `100000` minted on Sepolia): dispatch [`8b1691b3...`](https://stellar.expert/explorer/testnet/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28), [LayerZero Scan `DELIVERED`](https://testnet.layerzeroscan.com/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28), executor `lzReceive` [`0x44782e94...`](https://sepolia.etherscan.io/tx/0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8).
- **Axelar ITS (L07)**, `1.000000 ORBAX` burned, `1000000` minted: dispatch [`a1210f8e...`](https://stellar.expert/explorer/testnet/tx/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8), [Axelarscan](https://testnet.axelarscan.io/gmp/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8), Sepolia mint [`0xbaced0da...`](https://sepolia.etherscan.io/tx/0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3).
- Surface: **UI/API** can prepare these routes (`oft-stellar-sepolia-orblz-v1`, `its-stellar-sepolia-orbax-v1`); the recorded live runs were by **Script**. ORBAX deployment helper: `scripts/testnet/axelar-deploy-orbax.mjs`. Evidence files: `L06.json`, `L07.json`.

## 10. Settlement history and reconciliation (L08)

- Surface: **UI** `/app/ledger`, `/app/audit`, `/app/transfers`, `/app/transfers/[intentId]`; **API** `GET /api/v1/treasuries/{treasuryId}/ledger`, `.../audit-events`, `.../reports`, `GET /api/v1/intents/{intentId}/timeline` and `/receipt`.
- `L08` records the API mutation quickstart (signed wallet session cookies for writes; read-only health and routes unauthenticated) and references the L03 and L04 transactions. Its stated limitation: public TESTNET only.
- Ledger entries are append-only; PostgreSQL projections never authorize token movement (authority is on chain).
- Evidence file: `evidence/lead/live/L08.json`. Example clients: `examples/README.md` (`health`, `routes`, `quickstart`, `inspect`).

## Screenshots

Application screenshots are committed under `docs/assets/screenshots/`. They are light-theme fixture-mode captures listed in the manifest there. Retake them from the running app, including these routes:

- `/app` (overview)
- `/app/policies` (active policy)
- `/app/transfers/[intentId]` (evidence timeline)
- `/app/recovery` (claims)
- `/app/ledger` (reconciliation)

Brand assets are under `apps/web/public/brand/`.

## Deployed contract references

See the contract table in the [root README](../README.md) and [LIMITATIONS.md](LIMITATIONS.md) for every Soroban and Sepolia address used above.
