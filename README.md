<div align="center">

<img src="docs/assets/hero/tallyrail-hero.svg" alt="Orbitra: one treasury, multiple chains. Policy-controlled, recoverable cross-chain treasury settlement on Stellar." width="100%">

<br>

**Policy-controlled, recoverable settlement for cross-chain treasury operations.**<br>
One treasury. Multiple chains. Verify every outcome.

<sub>Formerly named Orbitra. Package, crate and contract identifiers keep the old name.</sub>

<br>

[**Launch testnet app**](https://orbitra.zerovant-labs.tech/app) &nbsp;|&nbsp;
[**Documentation**](docs/README.md) &nbsp;|&nbsp;
[**Demo guide**](docs/DEMO.md) &nbsp;|&nbsp;
[**Demo video**](docs/assets/demo/Orbitra-Product-Demo.mp4) &nbsp;|&nbsp;
[**Full Orbit video**](docs/assets/demo/Orbitra-Full-Orbit-Demo.mp4) &nbsp;|&nbsp;
[**On-chain evidence**](#on-chain-verification-evidence)

<sub>Testnet &nbsp;|&nbsp; Not audited &nbsp;|&nbsp; Stellar Testnet + Ethereum Sepolia &nbsp;|&nbsp; Test assets only &nbsp;|&nbsp; [License](LICENSE)</sub>

</div>

> **public testnet; unaudited; test assets only** (Stellar Testnet and Ethereum Sepolia, no mainnet). Read [Limitations](docs/LIMITATIONS.md) before relying on any claim below.

**The transfer arrived, but the deposit failed. Who controls the funds now?** The beneficiary of the claim in `OrbitraVault` on Sepolia: they can retry the deposit or reclaim the exact net amount. A deposit rejected for capacity can only be reclaimed, because the capacity is immutable.

- **No wallet:** open [the simulated walkthrough](https://orbitra.zerovant-labs.tech/judge).
- **A recorded reclaim:** [`0x2dc8dca3…5785`](https://sepolia.etherscan.io/tx/0x2dc8dca36b22a668eeb139bfb44d0335772a4f22f4d826977143ae13ad835785), from a low-capacity test vault, signed by a scripted wallet ([record](evidence/e01/testnet/cctp-web.md)).
- **Not deployed yet:** a [public settlement receipt and deposit preflight](docs/SETTLEMENT_RECEIPT.md), which states what was checked. Prior work is listed in the [disclosure](docs/FULL_ORBIT_DISCLOSURE.md).
- **Stellar tools used:** Soroban contracts, Stellar CLI, `@stellar/stellar-sdk`, SEP-10 sign-in, Stellar Asset Contracts and Circle CCTP V2 on Stellar.

---

## Tallyrail in 30 seconds

Tallyrail is **policy-controlled cross-chain treasury and settlement infrastructure**. It is not a bridge aggregator.

A bridge tells you a transfer was *delivered*. Tallyrail tells you whether the money you meant to move actually did its job, under rules your treasury approved in advance, and gives you a defined path when the final step fails.

1. A treasury publishes a **spending policy** on-chain: asset, routes, recipients, caps, approvers.
2. Every transfer must match that policy and be **approved by named humans** over the exact intent before it can leave.
3. Funds land in a **segregated destination claim**. The business action runs separately. If it fails, the funds stay in the claim for the beneficiary alone: retry, or reclaim once the claim is open (at once after a capacity rejection, otherwise after 24 hours).
4. An indexer and ledger record what happened. The database never grants authority.

<table>
<tr>
<td width="50%" valign="top">

**Without Tallyrail**

- "Delivered" is treated as "done"
- Shared keys or off-chain checks any wallet can bypass
- Agents either can sign everything or do nothing
- A failed destination call strands funds with no owner
- Fees, in-flight funds and 7-to-6 decimal rounding tracked by hand

</td>
<td width="50%" valign="top">

**With Tallyrail**

- Delivery and business outcome are separate, evidence-backed states
- Limits enforced inside a Soroban contract, bound to the exact intent digest
- Agents propose within a grant; humans authorize dispatch
- A failed deposit leaves funds in a beneficiary-only claim: retry, or reclaim when eligible
- Append-only ledger, audit events and reconciliation

</td>
</tr>
</table>

---

## What you can do today

<table>
<tr>
<td width="33%" valign="top">

**Define policy**<br>
Versioned on-chain rules: one asset, routes, beneficiaries, actions, per-intent, daily and cumulative caps, fee and native caps, minimum receipt, approval threshold.

</td>
<td width="33%" valign="top">

**Authorize exactly**<br>
Approvers sign the intent digest (`ORBITRA/INTENT/1`). Change anything after approval and verification fails. The proposer cannot approve their own intent.

</td>
<td width="33%" valign="top">

**Bound agents**<br>
Grants limit an agent to one route, one asset, a per-proposal cap and an expiry. Agents propose; they cannot dispatch.

</td>
</tr>
<tr>
<td valign="top">

**Settle over three rails**<br>
Circle CCTP V2 (USDC, both directions), LayerZero OFT V2 (`ORBLZ`) and Axelar ITS (`ORBAX`), outbound from Stellar to Sepolia.

</td>
<td valign="top">

**Recover eligible failures**<br>
On the outbound CCTP route a rejected destination action leaves funds in `OrbitraVault`. Only the beneficiary can act: reclaim, or retry where a retry can succeed (not after a capacity rejection).

</td>
<td valign="top">

**Reconcile**<br>
Intent timelines, ledger, audit events and reports through the API and web app. PostgreSQL is a projection, not authority.

</td>
</tr>
</table>

Who it is for: treasury teams, fintech liquidity desks, DAOs, DeFi protocol treasuries, businesses paying suppliers across chains, and developers embedding settlement. See [use cases](docs/USE_CASES.md).

<p align="center">
<img src="docs/assets/diagrams/use-cases.svg" alt="Seven treasury use cases, marked as implemented or illustrative." width="100%">
</p>

---

## How it works

<p align="center">
<img src="docs/assets/diagrams/settlement-lifecycle.svg" alt="Settlement lifecycle from intent and approval through reservation, source submission, provider delivery, destination receipt and action to COMPLETED, with DENIED, DELAYED and recovery branches." width="100%">
</p>

1. Admin signs in (Stellar SEP-10 challenge or SIWE), opens or registers an organization, deploys/links Stellar and Sepolia accounts.
2. Admin drafts a policy, simulates it and activates it on-chain as the next version.
3. A member, or an agent holding a grant, proposes an **intent** (route, amount, beneficiary, action). The API requests a quote.
4. The policy is evaluated deterministically. A denial stops here with a stable error.
5. The required number of distinct approvers approve the exact intent digest in their wallets.
6. The operator reserves budget and dispatches; the source transaction is prepared, signed and submitted.
7. The indexer tracks source finality, provider delivery and destination receipt.
8. On outbound CCTP the vault funds a claim and the action executes (`COMPLETED`); a capacity rejection, or a claim still funded after 24 hours, becomes `RECOVERABLE` and the beneficiary can `RECLAIM`. Retrying a capacity rejection cannot succeed.
9. The ledger and audit history record amounts, fees and evidence.

Statuses come from [`spec/domain-types.yaml`](spec/domain-types.yaml). Missing evidence is unknown, never success. Details: [User guide](docs/USER_GUIDE.md), [Settlement](docs/SETTLEMENT.md).

### Policy engine

<p align="center">
<img src="docs/assets/diagrams/policy-engine.svg" alt="Policy version fields checked against each intent in the Soroban TreasuryPolicy contract, producing allow or deny outcomes." width="100%">
</p>

A policy version holds: start and expiry, one permitted asset, allowed routes, approved beneficiaries, allowed destination actions, a per-intent cap, a daily cap, a cumulative exposure ceiling, an absolute provider fee cap, a native-token (XLM) cap, a minimum settlement amount, an approval threshold and the authorized approvers. Exposure is cumulative, not released on completion, and fee caps are absolute amounts, not percentages. Full semantics: [Treasury policies](docs/TREASURY_POLICIES.md).

### Agents propose, humans authorize

<p align="center">
<img src="docs/assets/diagrams/agent-approval.svg" alt="An agent with a grant proposes an intent; human approvers sign the exact digest; the operator reserves and dispatches. The agent cannot dispatch." width="100%">
</p>

The planner computes a deterministic deficit against a declared target and creates an explainable proposal. The contract re-checks the grant at approval, reservation and dispatch. A grant cap is a per-proposal cap, not a daily limit. There is no autonomous spending. See [Agent delegation](docs/AGENT_DELEGATION.md).

---

## Built with Stellar

Stellar is the source of policy authority for outbound treasury operations, not just a payment network attached to the UI.

| Stellar technology | How Tallyrail uses it | Inspect the implementation |
| :--- | :--- | :--- |
| Soroban smart contracts and Rust `soroban-sdk` | Enforce policy versions, exact-intent approvals, spending limits, agent grants, isolated `CreateContractV2` policies, and rail dispatch on Stellar Testnet. | [`TreasuryPolicy`](contracts/stellar/treasury-policy/), [`Cargo.toml`](Cargo.toml) |
| Stellar RPC | Simulate supported contract calls (`approve_funding`, `set_pause`, `revoke`, `remove`, `CreateContractV2`), relay leased XDR payloads, and read contract events. | [API rail preparation](crates/api/src/prep_r3.rs), [indexer RPC](crates/indexer/src/rpc.rs) |
| Stellar accounts and wallet authentication | Cryptographic SEP-10 XDR Ed25519 challenge login and single-use organization invites; inside `/app`, supports Varial (formerly Freighter), xBull, Hana, Albedo, LOBSTR, and lazy-loaded Stellar WalletConnect QR. | [Wallets and signing](docs/integrations/wallets.md), [wallet controller](apps/web/src/wallet-controller.ts) |
| Stellar Asset Contract (SAC) | `ORBLZ` uses a Stellar Asset Contract on the outbound OFT route. Stellar USDC and ORBLZ use 7 decimals (`gross % 10 == 0` enforced pre-dispatch); `ORBAX` uses 6 decimals. | [Route and asset details](docs/SUPPORTED_ROUTES.md), [money and precision](docs/concepts/money-fees-and-finality.md) |
| Stellar CLI and StellarExpert | The operator harness invokes Soroban contracts; reviewers can inspect testnet transactions through the recorded explorer links. | [Testnet harness](scripts/testnet/README.md), [release evidence](docs/reference/release-evidence.md) |
| Circle CCTP V2, LayerZero OFT V2, Axelar ITS | Connect Stellar Testnet to Sepolia: two USDC directions via CCTP and one outbound test-token route per additional rail. | [Provider integrations](docs/integrations/overview.md), [route matrix](#networks-assets-and-routes) |

The in-repository Rust (`orbitra-sdk`, `orbitra_sdk::r3`) and TypeScript (`@orbitra/sdk`, `@orbitra/sdk/r3`) SDKs provide typed access to the Tallyrail API. See [SDK guide](docs/developers/sdk.md) and [R3 OpenAPI spec](docs/developers/openapi-r3.yaml).

---

## Networks, assets and routes

<p align="center">
<img src="docs/assets/diagrams/network-topology.svg" alt="Stellar Testnet and Ethereum Sepolia connected by Circle CCTP, LayerZero and Axelar, with Tallyrail contracts on each chain." width="100%">
</p>

<p align="center">
<img src="docs/assets/diagrams/provider-routes.svg" alt="The four supported routes with direction, asset, operation, policy control and recovery support." width="100%">
</p>

All four routes are enabled in the testnet manifest and `LIVE_VERIFIED` (`R2.1`).

| Route ID | Direction | Provider | Asset | Operation | Policy-controlled | Recovery |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| `cctp-stellar-sepolia-usdc-v1` | Stellar to Sepolia (domain `27` to `0`) | Circle CCTP V2 | USDC | `TRANSFER_AND_ACTION` (`REFERENCE_DEPOSIT`) | Yes | Retry or beneficiary reclaim (a capacity retry cannot succeed) |
| `cctp-sepolia-stellar-usdc-v1` | Sepolia to Stellar (domain `0` to `27`) | Circle CCTP V2 | USDC | `TRANSFER` (assisted funding) | No (separate funding approval) | None |
| `oft-stellar-sepolia-orblz-v1` | Stellar to Sepolia (EID `40600` to `40161`) | LayerZero OFT V2 | `ORBLZ` test token | `TRANSFER` | Yes | None |
| `its-stellar-sepolia-orbax-v1` | Stellar to Sepolia | Axelar ITS | `ORBAX` test token | `TRANSFER` | Yes | None |

Only CCTP carries USDC. LayerZero and Axelar move purpose-built test tokens, outbound only. Inbound funding is assisted and is not policy-controlled. Details: [Supported routes](docs/SUPPORTED_ROUTES.md).

---

## Settlement and recovery

<p align="center">
<img src="docs/assets/diagrams/success-vs-recovery.svg" alt="Side-by-side: a completed 1 USDC outbound settlement versus a 2 USDC over-cap destination rejection that is reclaimed by the beneficiary." width="100%">
</p>

Recovery applies **only** to funds that reached `OrbitraVault` on the outbound CCTP route. It is not a reversal of a bridge transfer: the burn and mint stay final. LayerZero, Axelar and inbound CCTP have no recovery path. Guides: [Settlement](docs/SETTLEMENT.md), [Recovery](docs/RECOVERY.md).

---

## Product

### Demo video preview

Walkthrough (`2:45`, 1080p, light theme, machine voice and `.srt` captions), recorded 2026-12-24 from a local build in testnet mode: the policy preview (simulated), the signed-in workspace, then recorded testnet transfers, a reclaim, and the explorers.

<p align="center">
<a href="docs/assets/demo/Orbitra-Product-Demo.mp4" title="Open full 1080p narrated demo video">
  <img src="docs/assets/demo/orbitra-demo-preview.gif" alt="Tallyrail product demo animated preview: policy preview, recorded transactions and explorer proof." width="100%">
</a>
</p>

- **Full narrated MP4 (`2:45`, 1080p):** [docs/assets/demo/Orbitra-Product-Demo.mp4](docs/assets/demo/Orbitra-Product-Demo.mp4) ([direct raw download](https://github.com/Zerovant-Labs/orbitra/raw/main/docs/assets/demo/Orbitra-Product-Demo.mp4))
- **English subtitles (`.srt`):** [docs/assets/demo/Orbitra-Product-Demo.srt](docs/assets/demo/Orbitra-Product-Demo.srt)

Full Orbit demo (`2:46`, 1080p, dark theme, machine voice, burned-in and `.srt` captions), recorded 2026-12-26 on local testnet instances. Signed-in screens show real testnet records, signed in with a scripted wallet; the policy walkthrough is simulated; the settlement case is a recorded replay.

- **Full Orbit MP4:** [docs/assets/demo/Orbitra-Full-Orbit-Demo.mp4](docs/assets/demo/Orbitra-Full-Orbit-Demo.mp4) ([direct raw download](https://github.com/Zerovant-Labs/orbitra/raw/main/docs/assets/demo/Orbitra-Full-Orbit-Demo.mp4))
- **Subtitles (`.srt`):** [docs/assets/demo/Orbitra-Full-Orbit-Demo.srt](docs/assets/demo/Orbitra-Full-Orbit-Demo.srt)

### Web app

- **Live deployment:** [https://orbitra.zerovant-labs.tech](https://orbitra.zerovant-labs.tech) (`/`, `/app`, `/status`, `/integrations`, `/demo`, `/docs`).
- **Landing page:** the headline "One treasury. Multiple chains. Verify every outcome." beside a clickable settlement trace with a tab per rail (CCTP V2, LayerZero OFT V2, Axelar ITS), from Stellar Testnet to Ethereum Sepolia. Base, Arbitrum and Optimism appear dimmed and labelled **not supported**.
- **Navigation and themes:** the flat, neutral Porcelain design with one blue accent, a top testnet notice bar, search (`Cmd/Ctrl+K`), and one button that switches between dark (default) and light. The app sidebar groups pages by task.
- **Wallet setup inside `/app`:** a top-bar button opens one popup to choose a wallet, check the network, sign and link the account. It lists only detected wallets: Stellar (`Varial` formerly Freighter, `xBull`, `Hana`, `Albedo`, `LOBSTR`, Stellar WalletConnect when configured) and EVM via EIP-6963 (`MetaMask`, `Rabby`, `Coinbase Wallet`).
- **Self-hosted typography:** Space Grotesk and DM Sans under the SIL Open Font License 1.1 ([notice](apps/web/public/fonts/NOTICE.txt)).

### Screenshots

Captures from local fixture runs (`docs/assets/screenshots/MANIFEST.md`), separate from live testnet evidence.

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/assets/screenshots/preview-desktop-light.png" alt="Tallyrail quick preview." width="100%"><br>
<sub><strong>Quick preview.</strong> Guided, simulated walkthrough (<code>/judge</code>).</sub>
</td>
<td width="50%" valign="top">
<img src="docs/assets/screenshots/home-desktop-light.png" alt="Tallyrail landing page." width="100%"><br>
<sub><strong>Landing page.</strong> Hero and settlement trace (<code>/</code>).</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/assets/screenshots/app-overview-desktop-light.png" alt="Tallyrail app overview showing fixture data." width="100%"><br>
<sub><strong>App overview.</strong> Workspace console (<code>/app</code>).</sub>
</td>
<td width="50%" valign="top">
<img src="docs/assets/screenshots/integrations-desktop-light.png" alt="Tallyrail integrations page listing the supported routes." width="100%"><br>
<sub><strong>Route explorer.</strong> Supported routes and assets (<code>/integrations</code>).</sub>
</td>
</tr>
</table>

### Capability matrix

This matrix covers the deployed release. R4 work is listed [above](#r4-additions-not-released).

Legend: **Contract** = on-chain code in this repo; **API** = route in `crates/api`; **UI** = page in `apps/web`; **Live** = exercised on public testnet with recorded evidence; **Local** = covered by unit/integration tests.

| Capability | Contract | API | UI | Live evidence |
| :--- | :---: | :---: | :---: | :--- |
| Self-service org registration & single-use invitations | n/a | Yes | Yes | `L-R3-01` (`PENDING (PARTIAL)`: org `R3 Live`) |
| Isolated `CreateContractV2` treasury deployment | Yes | Yes | Yes | `L-R3-02` (`PENDING (PARTIAL)`: `946e0b47...` -> `CDSJ2VM6...`) |
| Versioned policy activation, revoke, pause | Yes | Yes | Yes | `L01`, `L05`; R3 matrix `PENDING` |
| Policy simulation & multi-approver exact-intent approval | Yes | Yes | Yes | `L03`, `L04`; R3 matrix `PENDING` |
| Budget reservation, dispatch, leased Soroban relay | Yes | Yes | Yes | `L03`, `L04`; `L-R3-10` `PENDING` |
| Agent grants and bounded proposals | Yes | Yes | Yes | Grants on-chain; planner Local; `L-R3-11` `PENDING` |
| Outbound CCTP USDC with destination retry & reclaim | Yes (EVM) | Yes | Yes | `L03`, `L04`; `L-R3-08` (`PENDING (PARTIAL)`: burn `79380e93...`) |
| Inbound CCTP USDC funding (assisted) | Yes | Yes | Yes | `L02`; `L-R3-05` `PENDING` |
| Outbound LayerZero OFT (`ORBLZ`) & Axelar ITS (`ORBAX`) | Yes | Yes | Yes | `L06`, `L07`; `L-R3-06`/`L-R3-07` `PENDING` |
| Ledger, audit events, reports, PostgreSQL reconciliation | n/a | Yes (`38` forced-RLS tables) | Yes | `L08`; `L-R3-12` `PENDING` |
| Webhook subscriptions | n/a | R4: signed delivery, tested with a local double only (`/capabilities` still reports `webhooks: false`) | No | None (local only) |
| Tallyrail CLI | No | No | No | Not provided. Use SDKs, `examples/`, `stellar` CLI and `scripts/testnet/` |
| Autonomous agent dispatch | No | No | No | Not supported |

---

## R4 additions (not released)

R4 code is merged into `main`. It is **not released and not independently reviewed**. A CCTP round trip by CLI ran on 2026-12-23 ([record](evidence/e01/testnet/cctp-live.md)). On 2026-12-24 the web app, API and indexer ran transfers in both directions, a rejected deposit with reclaim, approvals and governance on testnet, signed by a scripted test wallet, not a browser extension ([web verification record](docs/testing/web-verification.md)). LayerZero and Axelar have no R4 proof, Intent V2 is not used by the API or web, and `config/testnet.r2.1.manifest.json` still names the R2.1 contracts. See the [version matrix](docs/VERSIONS.md).

- **Treasury controls:** governance, weekly and monthly limits and holds, risk sources, exposure, valuation and stress, evidence and access.
- **Payments:** suppliers and payees, invoices, ERP and batch import, mandates and orders, mandated funding.
- **Settlement:** inbound attribution, segregated settlement plans, route comparison, forecasts.
- **Agents and integration:** scoped proposal tools, SDK API version `1.4.0` (TypeScript and Rust), stored webhook endpoints.

Several parts are inert: nothing delivers webhooks, nothing observes inbound payments or plan legs, and corridor and protocol qualification are blocked. See the [R4 status table](docs/ROADMAP.md#r4-local-work-not-released-not-verified-on-testnet) and [Limitations](docs/LIMITATIONS.md#4-r4-work).

**Upgrading:** migration `0029` erases webhook secrets stored in plaintext and disables those endpoints. Set `ORBITRA_WEBHOOK_SECRET_KEY` and register the endpoints again.

---

## Architecture and security

<p align="center">
<img src="docs/assets/diagrams/architecture.svg" alt="System architecture: web app, API, planner, indexer and PostgreSQL projection off-chain; Soroban policy and rail contracts and Sepolia vault on-chain; external providers." width="100%">
</p>

<p align="center">
<img src="docs/assets/diagrams/security-boundaries.svg" alt="Authorization and trust boundaries for admins, operator, agent, beneficiary, indexer and providers." width="100%">
</p>

- **Authority is on-chain.** PostgreSQL (forced RLS; `38/38` tables in the deployed R3 schema, `migrations/0001..0006`, with later migrations local only) and the indexer never create spend permission or fabricate receipt.
- **Humans authorize.** Agents propose; approvers sign the exact intent digest (`ORBITRA/INTENT/1`); the proposer cannot approve its own intent.
- **Cryptographic wallet auth & replay protection:** SEP-10 Ed25519 XDR (`Keypair.verify` + `ed25519-dalek`), EIP-4361 SIWE (EIP-191 low-S), OS CSPRNG nonces, strict `TESTNET` `ORBITRA_ORIGIN`, nonce and digest tracking on Stellar and `usedNonce`/`usedDigest` on `OrbitraVault`.
- **Trust assumptions:** Circle attesters, LayerZero and Axelar infrastructure, Stellar and Sepolia RPC providers.
- **Known limits:** unaudited; recovery applies only to outbound CCTP `ReferenceDeposit`; LayerZero and Axelar use test tokens; Stellar-to-Sepolia `USDC`/`ORBLZ` must satisfy 7-to-6 decimal precision (`gross % 10 == 0`); under narrowed `SE-R3-01`, EVM uses desktop EIP-6963 wallets while Stellar inside `/app` supports Varial, xBull, Hana, Albedo, LOBSTR, and WalletConnect QR; full `L-R3-01..L-R3-13` multi-wallet matrix remains `PENDING` until partner verification finishes.

Read [Architecture](docs/ARCHITECTURE.md), [Security](docs/SECURITY.md), [Demo](docs/demo/README.md), and [Limitations](docs/LIMITATIONS.md).

---

## On-chain verification evidence

Runtime config binds to [`config/testnet.manifest.json`](config/testnet.manifest.json), which names the web app's CCTP, LayerZero and Axelar contracts (spec digest `ccbe3abfe99b...`). See [current addresses](docs/reference/contract-addresses.md#current-manifest-2026-12-24). The table below is the dated R2.1 set in [`config/testnet.r2.1.manifest.json`](config/testnet.r2.1.manifest.json). Archived `HISTORICAL R2.1` proofs live in [`evidence/lead/live/`](evidence/lead/live); R3 proof matrix tracking is indexed in [proof-index.md](docs/demo/proof-index.md). Every proof is testnet; none is a mainnet or real-value claim.

Contracts the manifest and the web app name now: `RailCctp` (2026-12-25 UTC) and the LayerZero and Axelar sets (2026-12-26 UTC). The LayerZero and Axelar treasuries exist only in the local database that created them, so a fresh deployment [creates its own](docs/operators/deployment.md#a-fresh-database-creates-its-own-layerzero-and-axelar-treasuries). The collapsed table further down is the R2.1 set that the recorded proofs and the public site use.

| Component | Network | Address |
| :--- | :--- | :--- |
| `TreasuryPolicy` (CCTP) | `stellar:testnet` | [`CAK6JCTVEZZBEZTURGTC5UCTUUCXWRL456MUB7P3RWP4C5PCCAW6F2CT`](https://stellar.expert/explorer/testnet/contract/CAK6JCTVEZZBEZTURGTC5UCTUUCXWRL456MUB7P3RWP4C5PCCAW6F2CT) |
| `RailCctp` | `stellar:testnet` | [`CBXZQJMBIZ5XTGURQMESQWF3GAU6J6AB4ESGMVWE45JK4CAEEXDLMYAS`](https://stellar.expert/explorer/testnet/contract/CBXZQJMBIZ5XTGURQMESQWF3GAU6J6AB4ESGMVWE45JK4CAEEXDLMYAS) |
| `OrbitraVault` | `eip155:11155111` | [`0x6d2f3Df176f810D52Da3771F5C391616e79e3bCe`](https://sepolia.etherscan.io/address/0x6d2f3Df176f810D52Da3771F5C391616e79e3bCe) |
| `ReferenceDeposit` | `eip155:11155111` | [`0xA15a818c7DB36609D94090B682654e8878F786F5`](https://sepolia.etherscan.io/address/0xA15a818c7DB36609D94090B682654e8878F786F5) |
| `TreasuryPolicy` (LayerZero) | `stellar:testnet` | [`CBZO4NGZJA5UCWCT54KL5MFQLGJR5PMGH3CVJA3UFOWBUG3OAV2MC7EB`](https://stellar.expert/explorer/testnet/contract/CBZO4NGZJA5UCWCT54KL5MFQLGJR5PMGH3CVJA3UFOWBUG3OAV2MC7EB) |
| `RailLayerzero` | `stellar:testnet` | [`CAOU3L5KR4BTPABLNMVFGTH74XUTC6LCYXILITFIE3WPW5KBZ2PETA2K`](https://stellar.expert/explorer/testnet/contract/CAOU3L5KR4BTPABLNMVFGTH74XUTC6LCYXILITFIE3WPW5KBZ2PETA2K) |
| `ORBLZ` SAC | `stellar:testnet` | [`CBVS44AT2ZSSGX473ZEHP3SOFU6DC7ISWRNP2J7MT3MRY5ZJ7XZXY5KO`](https://stellar.expert/explorer/testnet/contract/CBVS44AT2ZSSGX473ZEHP3SOFU6DC7ISWRNP2J7MT3MRY5ZJ7XZXY5KO) |
| `OrbitraTestOFT` | `eip155:11155111` | [`0x50B497Eb474bF1989DF9bd0f0EBA6208B8E2D350`](https://sepolia.etherscan.io/address/0x50B497Eb474bF1989DF9bd0f0EBA6208B8E2D350) |
| `TreasuryPolicy` (Axelar) | `stellar:testnet` | [`CBSPLLAOLEY2AEYMXYXT7NGZD5GE35HKCG6K5HAQ4QLSKFIZ3UQLE45E`](https://stellar.expert/explorer/testnet/contract/CBSPLLAOLEY2AEYMXYXT7NGZD5GE35HKCG6K5HAQ4QLSKFIZ3UQLE45E) |
| `RailAxelar` | `stellar:testnet` | [`CCFOTSI62SW5PJ47GFWJKV76BEMU766UYTATOFLO2OR4WMLQNEFQG5OX`](https://stellar.expert/explorer/testnet/contract/CCFOTSI62SW5PJ47GFWJKV76BEMU766UYTATOFLO2OR4WMLQNEFQG5OX) |
| `ORBAX` ITS | `stellar:testnet` | [`CCQNIZ7CJRSAJV4TC6YTFS3HPUPJI2N6RGLDGA46S22FRDWAQI457OJQ`](https://stellar.expert/explorer/testnet/contract/CCQNIZ7CJRSAJV4TC6YTFS3HPUPJI2N6RGLDGA46S22FRDWAQI457OJQ) |
| `ORBAX` InterchainToken | `eip155:11155111` | [`0x11E2d9C7f2f50D03688D3BC0D10A524C7a694300`](https://sepolia.etherscan.io/address/0x11E2d9C7f2f50D03688D3BC0D10A524C7a694300) |

Deployed on 2026-12-25 UTC and tested with the Stellar CLI only, not configured in the app:

| Component | Network | Address |
| :--- | :--- | :--- |
| `TreasuryPolicy` (LayerZero) | `stellar:testnet` | [`CBUJO53ERDZSNGUIDA6NZ3TCGSEUNE6GMZBKLR3E25HG2DKWVX7MSYCC`](https://stellar.expert/explorer/testnet/contract/CBUJO53ERDZSNGUIDA6NZ3TCGSEUNE6GMZBKLR3E25HG2DKWVX7MSYCC) |
| `RailLayerzero` | `stellar:testnet` | [`CC5KYOMARTCLMO3D52LRDZNXOCXGNU6YAMSVSNNO2QOVCDGXBXWLVZDD`](https://stellar.expert/explorer/testnet/contract/CC5KYOMARTCLMO3D52LRDZNXOCXGNU6YAMSVSNNO2QOVCDGXBXWLVZDD) |
| `OrbitraTestOFT` | `eip155:11155111` | [`0x1607b2D4711bDf78B1A7566FE62d69B2d181Ad96`](https://sepolia.etherscan.io/address/0x1607b2D4711bDf78B1A7566FE62d69B2d181Ad96) |
| `TreasuryPolicy` (Axelar) | `stellar:testnet` | [`CCWKONMYEMDF7N5TDNHWB6CBUMJRDF3HPG43POOMSBF2DKWA47TOMQOX`](https://stellar.expert/explorer/testnet/contract/CCWKONMYEMDF7N5TDNHWB6CBUMJRDF3HPG43POOMSBF2DKWA47TOMQOX) |
| `RailAxelar` | `stellar:testnet` | [`CD66YZDOIBTGKN3ADUWWTQDH3H3MQ3VENUUJV2F77QEK66QI5T3GMM27`](https://stellar.expert/explorer/testnet/contract/CD66YZDOIBTGKN3ADUWWTQDH3H3MQ3VENUUJV2F77QEK66QI5T3GMM27) |
| `ORBAX` ITS | `stellar:testnet` | [`CBDEHONV64PFY7NL3E27WNSLVKDGAZ4L7X6E7LZIH3P4TGOIUZBRUL2U`](https://stellar.expert/explorer/testnet/contract/CBDEHONV64PFY7NL3E27WNSLVKDGAZ4L7X6E7LZIH3P4TGOIUZBRUL2U) |
| `ORBAX` InterchainToken | `eip155:11155111` | [`0x2f8019418101851d400B7dF352040E9d65F81D0b`](https://sepolia.etherscan.io/address/0x2f8019418101851d400B7dF352040E9d65F81D0b) |

<details>
<summary><strong>Deployed contracts</strong> (6 R2.1 Soroban, 4 EVM + partial R3 isolated contract)</summary>

<br>

| Component | Network | Address |
| :--- | :--- | :--- |
| `TreasuryPolicy` (R2.1 Soroban) | `stellar:testnet` | [`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`](https://stellar.expert/explorer/testnet/contract/CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ) |
| `TreasuryPolicy` (R3 partial deploy `L-R3-02`) | `stellar:testnet` | [`CDSJ2VM6UWA6DWE67OTHUX2TD4JILQRO7Q2V2CBGAYLS73JKYKVDUG2A`](https://stellar.expert/explorer/testnet/contract/CDSJ2VM6UWA6DWE67OTHUX2TD4JILQRO7Q2V2CBGAYLS73JKYKVDUG2A) |
| `RailCctp` (Soroban) | `stellar:testnet` | [`CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T`](https://stellar.expert/explorer/testnet/contract/CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T) |
| `RailLayerzero` (Soroban) | `stellar:testnet` | [`CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR`](https://stellar.expert/explorer/testnet/contract/CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR) |
| `RailAxelar` (Soroban) | `stellar:testnet` | [`CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE`](https://stellar.expert/explorer/testnet/contract/CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE) |
| `ORBLZ` SAC (Soroban) | `stellar:testnet` | [`CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO`](https://stellar.expert/explorer/testnet/contract/CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO) |
| `ORBAX` ITS (Soroban) | `stellar:testnet` | [`CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4`](https://stellar.expert/explorer/testnet/contract/CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4) |
| `OrbitraVault` (EVM) | `eip155:11155111` | [`0x1324eE360C5e0B18fc793DE9712F3266447Da7BA`](https://sepolia.etherscan.io/address/0x1324eE360C5e0B18fc793DE9712F3266447Da7BA) |
| `ReferenceDeposit` (EVM) | `eip155:11155111` | [`0x2A4951dec50691aCe423b828eDeA7bb190838F7d`](https://sepolia.etherscan.io/address/0x2A4951dec50691aCe423b828eDeA7bb190838F7d) |
| `OrbitraTestOFT` (EVM) | `eip155:11155111` | [`0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342`](https://sepolia.etherscan.io/address/0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342) |
| `ORBAX` InterchainToken (EVM) | `eip155:11155111` | [`0xd1b6312217c8ce503be60a067a3b70a663941d8a`](https://sepolia.etherscan.io/address/0xd1b6312217c8ce503be60a067a3b70a663941d8a) |

</details>

<details>
<summary><strong>Live verification cases</strong> (<code>L01</code>-<code>L08</code>, L1 reverts, and partial <code>R3</code> runs)</summary>

<br>

- **`L01` Policy upgrade and multi-rail wiring:** WASM `3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f` ([`f3cd5955...`](https://stellar.expert/explorer/testnet/tx/f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2)) and `set_rails` ([`e78ed10b...`](https://stellar.expert/explorer/testnet/tx/e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2))
- **`L02` Sepolia -> Stellar USDC:** Standard burn [`0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e`](https://sepolia.etherscan.io/tx/0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e) -> `mint_and_forward` [`3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc`](https://stellar.expert/explorer/testnet/tx/3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc); Fast burn [`0x880219d93b6e2f02b3ea83417363349d2df709a2ed7c1b25775e951e34105148`](https://sepolia.etherscan.io/tx/0x880219d93b6e2f02b3ea83417363349d2df709a2ed7c1b25775e951e34105148) -> [`4f3db6847737caf30be3cddeea7683cfe9f79cd162590cef6da96a4501d51763`](https://stellar.expert/explorer/testnet/tx/4f3db6847737caf30be3cddeea7683cfe9f79cd162590cef6da96a4501d51763)
- **`L03` Outbound `COMPLETED` (`1.0000000 USDC`):** Dispatch [`fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a`](https://stellar.expert/explorer/testnet/tx/fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a) -> `receiveCctp` [`0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e`](https://sepolia.etherscan.io/tx/0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e) -> `execute` [`0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1`](https://sepolia.etherscan.io/tx/0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1) -> `withdraw` [`0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f`](https://sepolia.etherscan.io/tx/0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f)
- **`L04` Over-cap recovery `RECLAIMED` (`2.0000000 USDC`):** Dispatch [`dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7`](https://stellar.expert/explorer/testnet/tx/dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7) -> `receiveCctp` [`0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf`](https://sepolia.etherscan.io/tx/0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf) -> `execute` rejected to `RECOVERABLE` [`0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832`](https://sepolia.etherscan.io/tx/0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832) -> beneficiary `reclaim` [`0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc`](https://sepolia.etherscan.io/tx/0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc)
- **`L05` Negative enforcement:** three read-only Soroban simulations (`--send=no`) against active policy version 4 returned `Contract, #6` (Amount dust), `#7` (Budget, minimum below floor) and `#8` (Approval, unapproved reserve); none exercises the `per_intent` cap. Paired with the L1 reverted transactions below.
- **`L06` LayerZero OFT V2 (`0.1000000 ORBLZ` = `1000000` atomic -> `100000` minted):** Dispatch [`8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28`](https://stellar.expert/explorer/testnet/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28) ([LayerZero Scan `DELIVERED`](https://testnet.layerzeroscan.com/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28)) -> Executor `lzReceive` [`0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8`](https://sepolia.etherscan.io/tx/0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8)
- **`L07` Axelar ITS (`1.000000 ORBAX` burned -> `1000000` minted):** Dispatch [`a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8`](https://stellar.expert/explorer/testnet/tx/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8) ([Axelarscan](https://testnet.axelarscan.io/gmp/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8)) -> Sepolia mint [`0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3`](https://sepolia.etherscan.io/tx/0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3)
- **`L08` API and reconciliation walkthrough** against the public testnet (see [evidence/lead/live/L08.json](evidence/lead/live/L08.json) for its stated limitations).
- **Adversarial L1 `FAILED` enforcement:** duplicate `OrbitraVault.receiveCctp` [`0x65dab2fb...`](https://sepolia.etherscan.io/tx/0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4) and non-endpoint `OrbitraTestOFT.lzReceive` [`0xe587f540...`](https://sepolia.etherscan.io/tx/0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299) reverted on Sepolia (`status 0x0`).
- **Partial R3 runs (`PENDING` overall matrix `L-R3-01..L-R3-13`):** self-service SEP-10 org `R3 Live` (`b3e2593b-545c-46b5-b208-4b0aacb5fad3`, `L-R3-01` partial), user-signed `CreateContractV2` isolated policy `CDSJ2VM6...` ([`946e0b47...`](https://stellar.expert/explorer/testnet/tx/946e0b472431c65dcfd77404ab6b4d16e3ee22d598d6ac45357f76b730a3318b), `L-R3-02` partial), and `2.0 USDC` timelock source dispatch ([`79380e93...`](https://stellar.expert/explorer/testnet/tx/79380e93502d0e28f6e701b7946b46f3190e90a40b9b0523e5b2060612a3caf2), `L-R3-08` partial, awaiting `receiveCctp` and `86400s` timelock completion).

</details>

---

## Developer quickstart

Local web app, no API, database, wallet or testnet funds. Needs Node `22.22.0` and `pnpm` `10.32.1`.

```bash
git clone https://github.com/Zerovant-Labs/orbitra.git && cd orbitra
pnpm install --frozen-lockfile
pnpm --filter @orbitra/web build
pnpm --filter @orbitra/web start      # http://localhost:3000, ORBITRA_MODE defaults to LOCAL
```

Expected: `/`, `/judge`, `/demo` and `/verify` load. `/healthz` answers `503` because no API is running. Stop with `Ctrl+C`.

The API, indexer and PostgreSQL need the variables in [`.env.example`](.env.example): see [Local development](docs/operators/local-development.md) or `docker compose --profile foundation up --build`.

<details>
<summary><strong>Full verification (advanced)</strong></summary>

<br>

The browser suite needs `ORBITRA_PLAYWRIGHT_CORE` set to an installed `playwright-core` directory. Also needs Rust `1.100.1` with `wasm32v1-none`, Python `3.14`, Foundry `1.5.1`, `solc` `0.8.30`, PostgreSQL `17.10+` or Docker, `jq` and `gitleaks`.

```bash
bash scripts/bootstrap.sh
bash scripts/doctor.sh
bash scripts/check-schema.sh
ORBITRA_RUN_PLAYWRIGHT=1 bash scripts/verify-worker.sh ALL
pnpm --filter @orbitra/web test:e2e
bash scripts/test-db.sh
bash scripts/audit-coverage.sh
pnpm test:evidence
env -u ORBITRA_MANIFEST node scripts/verify-evidence.mjs
bash scripts/scan-secrets.sh
ORBITRA_MODE=TESTNET bash scripts/release-check.sh   # does not pass today, see below
```

`release-check.sh` does not pass on the current tree, so no release is promoted from it. The secret scan and coverage audit it runs do pass. `check-schema.sh` needs the Python packages in `scripts/requirements.txt`, which `scripts/bootstrap.sh` installs. Earlier results of every check are in [Final pass status](docs/testing/final-pass-status.md).

</details>

Use the API from code with the in-repo SDKs (`@orbitra/sdk` and `@orbitra/sdk/r3` are private workspace packages, or `orbitra_sdk::r3`) or the example clients in [examples/](examples/README.md) (`health`, `routes`, `quickstart`, `inspect`). Build Soroban WASM with:

```bash
cargo build --release --target wasm32v1-none --locked --offline \
  -p orbitra-treasury-policy -p orbitra-soroban-cctp \
  -p orbitra-soroban-layerzero -p orbitra-soroban-axelar
```

Live harnesses: [scripts/testnet/README.md](scripts/testnet/README.md). Guides: [Integration](docs/INTEGRATION.md), [Testing](docs/TESTING.md).

---

## Repository layout

| Path | Contents |
| :--- | :--- |
| `contracts/stellar/` | Soroban contracts (`treasury-policy`, `rail-cctp`, `rail-layerzero`, `rail-axelar`) |
| `contracts/external/` | Solidity (`OrbitraVault`, `ReferenceDeposit`, `OrbitraTestOFT`) |
| `crates/` | domain, settlement reducer, rail clients, `orbitra-api`, `orbitra-indexer`, `orbitra-sdk`, `orbitra-agent` |
| `packages/` | `@orbitra/generated-types`, `@orbitra/sdk` |
| `apps/web/` | Next.js web console, docs portal and marketing site |
| `migrations/`, `spec/`, `config/`, `scripts/`, `evidence/`, `docs/`, `examples/` | schema, canonical specs, runtime config, tooling, proofs, documentation, example clients |

## Roadmap, contributing and license

[Roadmap](docs/ROADMAP.md) | [Contributing](CONTRIBUTING.md) | [Security policy](SECURITY.md) | [Changelog](CHANGELOG.md)

Licensed under [LICENSE](LICENSE). See [NOTICE](NOTICE) for third-party and dependency notices.

## Documentation

Start at the [documentation hub](docs/README.md), or jump to:

[Product](docs/PRODUCT.md) | [Use cases](docs/USE_CASES.md) | [User guide](docs/USER_GUIDE.md) | [Treasury policies](docs/TREASURY_POLICIES.md) | [Agent delegation](docs/AGENT_DELEGATION.md) | [Supported routes](docs/SUPPORTED_ROUTES.md) | [Settlement](docs/SETTLEMENT.md) | [Recovery](docs/RECOVERY.md) | [Architecture](docs/ARCHITECTURE.md) | [Integration](docs/INTEGRATION.md) | [Demo](docs/DEMO.md) | [Security](docs/SECURITY.md) | [Limitations](docs/LIMITATIONS.md) | [Testing](docs/TESTING.md) | [Glossary](docs/GLOSSARY.md)
