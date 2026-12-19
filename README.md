<div align="center">

<img src="docs/assets/hero/orbitra-hero.svg" alt="Orbitra: one treasury, multiple chains. Policy-controlled, recoverable cross-chain treasury settlement on Stellar." width="100%">

<br>

**Policy-controlled, recoverable settlement for cross-chain treasury operations.**<br>
Move capital. Verify outcomes.

<br>

[**Launch testnet app**](https://orbitra.79-137-204-191.nip.io/app) &nbsp;|&nbsp;
[**Documentation**](docs/README.md) &nbsp;|&nbsp;
[**Demo guide**](docs/DEMO.md) &nbsp;|&nbsp;
[**On-chain evidence**](#on-chain-verification-evidence)

<sub>Testnet prototype &nbsp;|&nbsp; Unaudited &nbsp;|&nbsp; Stellar Testnet + Ethereum Sepolia &nbsp;|&nbsp; Test assets only &nbsp;|&nbsp; [License](LICENSE)</sub>

</div>

> **Status: public testnet prototype (Stellar Testnet + Ethereum Sepolia). Unaudited. Test assets only. No mainnet.** Read [Limitations](docs/LIMITATIONS.md) before relying on any claim below.

---

## Orbitra in 30 seconds

Orbitra is **policy-controlled cross-chain treasury and settlement infrastructure**. It is not a bridge aggregator.

A bridge tells you a transfer was *delivered*. Orbitra tells you whether the money you meant to move actually did its job, under rules your treasury approved in advance, and gives you a defined path when the final step fails.

1. A treasury publishes a **spending policy** on-chain: asset, routes, recipients, caps, approvers.
2. Every transfer must match that policy and be **approved by named humans** over the exact intent before it can leave.
3. Funds land in a **segregated destination claim**. The business action runs separately, and if it fails the beneficiary can retry or reclaim the exact funded amount.
4. An indexer and ledger record what happened. The database never grants authority.

<table>
<tr>
<td width="50%" valign="top">

**Without Orbitra**

- "Delivered" is treated as "done"
- Shared keys or off-chain checks any wallet can bypass
- Agents either can sign everything or do nothing
- A failed destination call strands funds with no owner
- Fees, in-flight funds and 7-to-6 decimal rounding tracked by hand

</td>
<td width="50%" valign="top">

**With Orbitra**

- Delivery and business outcome are separate, evidence-backed states
- Limits enforced inside a Soroban contract, bound to the exact intent digest
- Agents propose within a grant; humans authorize dispatch
- Eligible failures sit in a beneficiary-only claim with retry and reclaim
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
On the outbound CCTP route a rejected destination action leaves funds in `OrbitraVault`. Only the beneficiary can retry or reclaim.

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

1. Admin signs in (Stellar SEP-10 session), opens a treasury and links Stellar and Sepolia accounts.
2. Admin drafts a policy, simulates it and activates it on-chain as the next version.
3. A member, or an agent holding a grant, proposes an **intent** (route, amount, beneficiary, action). The API requests a quote.
4. The policy is evaluated deterministically. A denial stops here with a stable error.
5. The required number of distinct approvers approve the exact intent digest in their wallets.
6. The operator reserves budget and dispatches; the source transaction is prepared, signed and submitted.
7. The indexer tracks source finality, provider delivery and destination receipt.
8. On outbound CCTP the vault funds a claim and the action executes (`COMPLETED`); if it fails the intent becomes `RECOVERABLE` and the beneficiary can retry or `RECLAIM`.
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

## Networks, assets and routes

<p align="center">
<img src="docs/assets/diagrams/network-topology.svg" alt="Stellar Testnet and Ethereum Sepolia connected by Circle CCTP, LayerZero and Axelar, with Orbitra contracts on each chain." width="100%">
</p>

<p align="center">
<img src="docs/assets/diagrams/provider-routes.svg" alt="The four supported routes with direction, asset, operation, policy control and recovery support." width="100%">
</p>

All four routes are enabled in the testnet manifest and `LIVE_VERIFIED`.

| Route ID | Direction | Provider | Asset | Operation | Policy-controlled | Recovery |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| `cctp-stellar-sepolia-usdc-v1` | Stellar to Sepolia (domain `27` to `0`) | Circle CCTP V2 | USDC | `TRANSFER_AND_ACTION` (`REFERENCE_DEPOSIT`) | Yes | Retry, then beneficiary reclaim |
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

### Screenshots

Genuine captures of the live testnet deployment, unedited apart from compression. Public pages show real content. The `/app` workspace is shown in its **signed-out state** (no wallet was connected), so it demonstrates layout and navigation, not treasury data.

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/assets/screenshots/home-desktop-dark.png" alt="Orbitra landing page with hero and interactive settlement graph." width="100%"><br>
<sub><strong>Landing page.</strong> Hero and interactive settlement graph (<code>/</code>).</sub>
</td>
<td width="50%" valign="top">
<img src="docs/assets/screenshots/integrations-desktop-dark.png" alt="Orbitra integrations page listing supported routes and providers." width="100%"><br>
<sub><strong>Route explorer.</strong> Supported networks, assets and routes (<code>/integrations</code>).</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/assets/screenshots/product-desktop-dark.png" alt="Orbitra product page describing treasury, policy and settlement workflow." width="100%"><br>
<sub><strong>Product overview.</strong> Policy, settlement and recovery (<code>/product</code>).</sub>
</td>
<td width="50%" valign="top">
<img src="docs/assets/screenshots/demo-desktop-dark.png" alt="Orbitra demo page presenting the testnet walkthrough." width="100%"><br>
<sub><strong>Demo.</strong> Testnet walkthrough and evidence (<code>/demo</code>).</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/assets/screenshots/app-policies-desktop-dark.png" alt="Orbitra app policies page in its signed-out state asking the user to connect a wallet." width="100%"><br>
<sub><strong>Policies workspace, signed out.</strong> Requires a connected wallet and session (<code>/app/policies</code>).</sub>
</td>
<td width="50%" valign="top">
<img src="docs/assets/screenshots/docs-policies-desktop-dark.png" alt="Orbitra documentation portal showing the spending policies page." width="100%"><br>
<sub><strong>Documentation portal.</strong> Spending policies (<code>/docs/concepts/policies</code>).</sub>
</td>
</tr>
</table>

Signed-in views of the transfer, approval, recovery and ledger screens are not captured yet; see [docs/assets/screenshots/MANIFEST.md](docs/assets/screenshots/MANIFEST.md) for every capture and its exact state.

### Capability matrix

Legend: **Contract** = on-chain code in this repo; **API** = route in `crates/api`; **UI** = page in `apps/web`; **Live** = exercised on public testnet with recorded evidence; **Local** = covered by local tests only.

| Capability | Contract | API | UI | Live evidence |
| :--- | :---: | :---: | :---: | :--- |
| Versioned policy activation, revoke, pause | Yes | Yes | Yes | `L01`, `L05` |
| Policy simulation | n/a | Yes | Yes | Local |
| Multi-approver exact-intent approval | Yes | Yes | Yes | `L03`, `L04` |
| Budget reservation, dispatch, void, expire | Yes | Yes | Yes | `L03`, `L04` |
| Agent grants and bounded proposals | Yes | Yes | Yes | Grants on-chain; planner Local |
| Outbound CCTP USDC with destination action | Yes | Yes | Yes | `L03` |
| Destination retry and beneficiary reclaim | Yes (EVM) | Yes | Yes | `L04` |
| Inbound CCTP USDC funding (assisted) | Yes | Yes | Yes | `L02` |
| Outbound LayerZero OFT (ORBLZ) | Yes | Yes | Yes | `L06` |
| Outbound Axelar ITS (ORBAX) | Yes | Yes | Yes | `L07` |
| Ledger, audit events, reports, reconciliation | n/a | Yes | Yes | `L08` |
| Webhook subscriptions | n/a | Specified in OpenAPI only; not routed (`/capabilities` reports `webhooks: false`) | No | Not available |
| Orbitra CLI | No | No | No | Not provided. Use SDKs, `examples/`, `stellar` CLI and `scripts/testnet/` |
| Autonomous agent dispatch | No | No | No | Not supported |

---

## Architecture and security

<p align="center">
<img src="docs/assets/diagrams/architecture.svg" alt="System architecture: web app, API, planner, indexer and PostgreSQL projection off-chain; Soroban policy and rail contracts and Sepolia vault on-chain; external providers." width="100%">
</p>

<p align="center">
<img src="docs/assets/diagrams/security-boundaries.svg" alt="Authorization and trust boundaries for admins, operator, agent, beneficiary, indexer and providers." width="100%">
</p>

- **Authority is on-chain.** PostgreSQL and the indexer never create spend permission or fabricate receipt.
- **Humans authorize.** Agents propose; approvers sign the exact intent digest; the proposer cannot approve its own intent.
- **Replay protection:** nonce and digest tracking on Stellar and `usedNonce`/`usedDigest` on the vault.
- **Trust assumptions:** Circle attesters, LayerZero and Axelar infrastructure, Stellar and Sepolia RPC providers.
- **Known limits:** a single test admin key controls the shared testnet policy contract (`L01`); unaudited; recovery on one route only; LayerZero and Axelar use test tokens; amounts must satisfy 7-to-6 decimal precision (`gross % 10 == 0`); features on the unmerged `integration/r3` branch (wallet picker, organization invites) are not documented here as shipped.

Read [Architecture](docs/ARCHITECTURE.md), [Security](docs/SECURITY.md) and [Limitations](docs/LIMITATIONS.md).

---

## On-chain verification evidence

Runtime config is bound to `config/testnet.manifest.json` (`revision = R2.1`, `specDigest = e031886a57b05f289cb1cb14c5596d9c3ff36b16d4f267c2b48fc416806cd691`) with `orbitra-api`, `orbitra-web`, `orbitra-indexer` and PostgreSQL 17. Evidence JSON for each case lives in [`evidence/lead/live/`](evidence/lead/live). Every proof is testnet; none is a mainnet or real-value claim.

<details>
<summary><strong>Deployed contracts</strong> (6 Soroban, 4 EVM)</summary>

<br>

| Component | Network | Address |
| :--- | :--- | :--- |
| `TreasuryPolicy` (Soroban) | `stellar:testnet` | [`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`](https://stellar.expert/explorer/testnet/contract/CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ) |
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
<summary><strong>Live verification cases</strong> (<code>L01</code>-<code>L08</code> and L1 adversarial proofs)</summary>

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

</details>

---

## Developer quickstart

<details open>
<summary><strong>Prerequisites</strong></summary>

<br>

Rust `1.100.1` with target `wasm32v1-none`; Node `v22.22.0` and `pnpm` `10.32.1`; Python `3.14`; Foundry `1.5.1` and `solc` `0.8.30`; PostgreSQL `17.10+` or Docker; `jq` and `gitleaks`.

</details>

```bash
# Clean-clone verification, from the repository root
bash scripts/bootstrap.sh
bash scripts/doctor.sh
bash scripts/check-schema.sh
ORBITRA_RUN_PLAYWRIGHT=1 bash scripts/verify-worker.sh ALL
bash scripts/test-db.sh
ORBITRA_MODE=TESTNET bash scripts/release-check.sh
```

Run the web app locally (`ORBITRA_MODE=LOCAL` uses frozen fixtures and loopback mocks):

```bash
pnpm --filter @orbitra/web build
pnpm --filter @orbitra/web start
# or: docker compose --profile foundation up --build
```

Use the API from code with the in-repo SDKs (`@orbitra/sdk` is private and not published to npm) or the example clients in [examples/](examples/README.md) (`health`, `routes`, `quickstart`, `inspect`). Build Soroban WASM with:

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
