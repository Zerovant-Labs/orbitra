# Orbitra

**One treasury. Multiple chains.** Move capital. Verify outcomes.

Orbitra is policy-controlled, recoverable settlement infrastructure for cross-chain treasury operations. It is not a bridge aggregator. A bridge tells you a transfer was delivered; Orbitra tells you whether the money you meant to move actually did its job, under rules your treasury approved in advance, and gives you a defined path when the last step fails.

> **Status: public testnet prototype (Stellar Testnet + Ethereum Sepolia). Unaudited. Test assets only. No mainnet.** Read [Limitations](docs/LIMITATIONS.md) before relying on any claim below.

## 1. In 30 seconds

- **The problem:** moving funds across chains is easy to start and hard to trust. Funds can arrive but the business action that was supposed to use them can fail, and nobody is clearly allowed to move the money in the first place.
- **What Orbitra does:** a treasury publishes a spending policy on-chain (assets, routes, recipients, caps, approvers). Every transfer must match that policy and be approved by named humans before it can leave. Funds arrive at a destination vault that applies a specific action and, if that action fails, holds the funds in a claim only the named beneficiary can retry or reclaim.
- **What is proven today:** real USDC settlement in both directions via Circle CCTP V2, a controlled destination failure that ended in an on-chain reclaim, and test-token transfers over LayerZero OFT V2 and Axelar ITS. Transaction links are in [section 15](#15-on-chain-verification-evidence).
- **What is not:** autonomous agent spending, mainnet, real funds, an audit, or recovery for every route. See [section 16](#16-security-model-and-limitations).

## 2. Links

| What | Where |
| :--- | :--- |
| Live testnet app and API | [orbitra.79-137-204-191.nip.io](https://orbitra.79-137-204-191.nip.io) (`/`, `/app`, `/status`, `/integrations`, `/demo`, `/docs`) |
| Demo guide (judges) | [docs/DEMO.md](docs/DEMO.md) |
| Documentation portal | `/docs` on the live site; sources in [docs/](docs/) |
| Verification evidence | [evidence/lead/live/](evidence/lead/live) (`L01`-`L08`), [config/testnet.manifest.json](config/testnet.manifest.json), [docs/TESTING.md](docs/TESTING.md) |
| API contract | [spec/openapi.yaml](spec/openapi.yaml) |

Runtime config is bound to `config/testnet.manifest.json` (`revision = R2.1`, `specDigest = e031886a57b05f289cb1cb14c5596d9c3ff36b16d4f267c2b48fc416806cd691`) with `orbitra-api`, `orbitra-web`, `orbitra-indexer` and PostgreSQL 17.

## 3. What Orbitra is

A treasury control plane plus settlement layer made of:

- a Soroban **TreasuryPolicy** contract that holds versioned spending rules, approvals, agent grants, budget reservations and dispatch;
- three Soroban **rail contracts** (CCTP, LayerZero OFT, Axelar ITS) that only the policy contract can drive;
- an EVM **OrbitraVault** and **ReferenceDeposit** on Sepolia that receive CCTP funds into a segregated claim, apply one supported destination action and support retry or reclaim;
- an API, indexer and PostgreSQL projection for intents, timelines, ledger and audit history;
- a web app, a TypeScript SDK (`packages/sdk`) and a Rust SDK (`crates/sdk`), plus a deterministic bounded planner (`crates/agent`).

Deep dive: [docs/PRODUCT.md](docs/PRODUCT.md).

## 4. The real-world problem

1. **Delivery is not settlement.** A bridge can report "delivered" while the invoice payment, deposit or contract call that was the reason for the transfer reverted.
2. **Authority is vague.** Treasury teams share keys or rely on off-chain checks that an independent wallet can bypass.
3. **Agents are risky.** Automation that can sign can drain; automation that cannot act is not useful.
4. **Accounting is fragmented.** In-flight funds, fees, rounding between chains (7-decimal Stellar vs 6-decimal EVM USDC) and failed actions are tracked by hand.

## 5. How Orbitra solves it

| Problem | Orbitra mechanism | Where enforced |
| :--- | :--- | :--- |
| Unauthorized or oversized transfers | Versioned policy: asset, routes, beneficiaries, actions, per-intent, daily and cumulative caps, fee caps, minimum receipt, approval threshold | Soroban `TreasuryPolicy` |
| Tampering after approval | Approvals bind to the exact intent digest (`ORBITRA/INTENT/1`); any change fails verification | Soroban `TreasuryPolicy` |
| Agent overreach | Grants bound to one agent, route, asset, per-proposal cap and expiry; agents can only propose; humans approve the exact digest | Soroban `TreasuryPolicy`, `crates/agent` |
| Delivered but not applied | Destination claim in `OrbitraVault`; action applied separately and verified by balance delta | Sepolia `OrbitraVault` |
| Failed destination action | Retry, or beneficiary-only single reclaim of the exact funded amount | Sepolia `OrbitraVault` |
| Unclear accounting | Indexer, append-only ledger and audit events; Postgres is a projection, never authority | `crates/indexer`, `migrations/` |

## 6. Target customers and use cases

Treasury teams, fintech liquidity desks, DAOs, DeFi protocol treasuries, businesses paying suppliers across chains, developers embedding settlement through the API/SDK, and teams that want bounded agent proposals. Each workflow, with controls and exactly what is implemented today versus illustrative, is in [docs/USE_CASES.md](docs/USE_CASES.md):

cross-chain rebalancing, supplier payments, DAO treasury governance, fintech liquidity management, DeFi treasury operations, bounded agent operations, embedded settlement.

## 7. Capability matrix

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

## 8. End-to-end workflow

1. Admin signs in (Stellar SEP-10 session) and creates or opens a treasury, linking Stellar and Sepolia accounts.
2. Admin drafts a policy, simulates it, and activates it on-chain as the next version.
3. A member, or an agent holding a grant, proposes an **intent** with a route, amount, beneficiary and action. The API requests a quote.
4. The policy is evaluated deterministically; a denial stops here with a stable error.
5. The required number of distinct approvers approve the exact intent digest in their wallets.
6. The operator reserves budget and dispatches. The source transaction is prepared, signed and submitted.
7. The indexer tracks source finality, provider delivery and destination receipt.
8. On CCTP outbound the vault funds a claim, the action executes, and the intent becomes `COMPLETED`; if it fails it becomes `RECOVERABLE` and the beneficiary can retry or `RECLAIM`.
9. The ledger and audit history record amounts, fees and evidence.

Step-by-step with who can do what: [docs/USER_GUIDE.md](docs/USER_GUIDE.md).

## 9. Treasury policy engine and governance

A policy version contains: start and expiry, one permitted asset, allowed routes, approved beneficiaries, allowed destination actions, a per-intent cap, a daily cap, a cumulative exposure ceiling, an absolute provider fee cap, a native-token (XLM) cap, a minimum settlement amount, an approval threshold and the authorized approvers.

Precise semantics (and common misreadings, such as exposure being cumulative rather than released, and fee caps being absolute amounts rather than percentages) are in [docs/TREASURY_POLICIES.md](docs/TREASURY_POLICIES.md).

## 10. Agent delegation and authorization boundaries

An agent address receives a **grant**: one route, one asset, a per-proposal amount cap and an expiry. The planner computes a deterministic deficit against a declared target and creates an explainable **proposal**. **The agent cannot dispatch.** A human approves the exact intent, and the contract checks the grant again at approval, reservation and dispatch. A grant cap is not a daily limit. See [docs/AGENT_DELEGATION.md](docs/AGENT_DELEGATION.md).

## 11. Supported networks, assets and routes

Networks: `stellar:testnet` and `eip155:11155111` (Ethereum Sepolia). All four routes are enabled in the testnet manifest and `LIVE_VERIFIED`.

| Route ID | Direction | Provider | Asset | Operation | Policy-controlled | Recovery |
| :--- | :--- | :--- | :--- | :--- | :---: | :--- |
| `cctp-stellar-sepolia-usdc-v1` | Stellar to Sepolia (domain `27` to `0`) | Circle CCTP V2 | USDC | `TRANSFER_AND_ACTION` (`REFERENCE_DEPOSIT`) | Yes | Retry, then beneficiary reclaim |
| `cctp-sepolia-stellar-usdc-v1` | Sepolia to Stellar (domain `0` to `27`) | Circle CCTP V2 | USDC | `TRANSFER` (assisted funding) | No (separate funding approval) | None |
| `oft-stellar-sepolia-orblz-v1` | Stellar to Sepolia (EID `40600` to `40161`) | LayerZero OFT V2 | `ORBLZ` test token | `TRANSFER` | Yes | None |
| `its-stellar-sepolia-orbax-v1` | Stellar to Sepolia | Axelar ITS | `ORBAX` test token | `TRANSFER` | Yes | None |

Only CCTP carries USDC. LayerZero and Axelar move purpose-built test tokens, and neither is bidirectional here. Details: [docs/SUPPORTED_ROUTES.md](docs/SUPPORTED_ROUTES.md).

## 12. Settlement lifecycle and recovery

Statuses (from `spec/domain-types.yaml`): `DRAFT`, `DENIED`, `AWAITING_APPROVAL`, `AUTHORIZED`, `RESERVED`, `PREPARED`, `SUBMISSION_UNKNOWN`, `SUBMITTED`, `FAILED_SOURCE`, `FINALIZED`, `PENDING`, `DELAYED`, `DELIVERED`, `RECEIVED`, `ACTION_PENDING`, `ACTION_FAILED`, `RECOVERABLE`, `RETRY_PENDING`, `COMPLETED`, `RECLAIMED`, `RECONCILIATION_REQUIRED`, `CANCELLED`, `EXPIRED`. Missing evidence is unknown, never success.

Recovery applies **only** to funds that reached the Orbitra `OrbitraVault` on the outbound CCTP route. It is not a reversal of a bridge transfer, and LayerZero, Axelar and inbound CCTP have no recovery path. Guides: [docs/SETTLEMENT.md](docs/SETTLEMENT.md), [docs/RECOVERY.md](docs/RECOVERY.md).

## 13. System architecture

```mermaid
flowchart LR
  subgraph Human["Humans and wallets"]
    ADM[Admins / approvers]
    OPS[Operator]
  end
  subgraph Off["Off-chain, non-authoritative"]
    WEB[apps/web]
    API[orbitra-api]
    PLAN[orbitra-agent planner]
    IDX[orbitra-indexer]
    PG[(PostgreSQL 17 projections)]
  end
  subgraph Stellar["Stellar Testnet, authoritative"]
    POL[TreasuryPolicy]
    RC[RailCctp]
    RL[RailLayerzero]
    RA[RailAxelar]
  end
  subgraph Providers["External providers"]
    CCTP[Circle CCTP V2 + Iris]
    LZ[LayerZero V2]
    AX[Axelar ITS]
  end
  subgraph Sepolia["Ethereum Sepolia"]
    VAULT[OrbitraVault]
    REF[ReferenceDeposit]
    OFT[OrbitraTestOFT]
    ITK[ORBAX InterchainToken]
  end
  ADM --> WEB --> API
  PLAN --> API
  API --> PG
  OPS --> POL
  ADM -->|approve digest| POL
  POL --> RC & RL & RA
  RC --> CCTP --> VAULT --> REF
  RL --> LZ --> OFT
  RA --> AX --> ITK
  IDX -->|observe| Stellar & Sepolia & Providers
  IDX --> PG
```

Eight detailed diagrams are in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## 14. Live demonstration and screenshots

[docs/DEMO.md](docs/DEMO.md) walks through treasury access, policy inspection, intent creation, approvals, a completed outbound USDC settlement, a policy rejection, a recoverable destination action and reclaim, inbound USDC funding, LayerZero and Axelar transfers, and history and reconciliation, noting for each step whether it runs in the UI, the API, or only by script or direct contract call.

No application screenshots are committed yet. We do not substitute mock-ups; the demo guide lists the exact routes to capture.

## 15. On-chain verification evidence

### Deployed contracts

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

### Live verification (`L01`-`L08` + L1 adversarial proofs)

- **`L01` Policy upgrade and multi-rail wiring:** WASM `3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f` ([`f3cd5955...`](https://stellar.expert/explorer/testnet/tx/f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2)) and `set_rails` ([`e78ed10b...`](https://stellar.expert/explorer/testnet/tx/e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2))
- **`L02` Sepolia -> Stellar USDC:** Standard burn [`0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e`](https://sepolia.etherscan.io/tx/0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e) -> `mint_and_forward` [`3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc`](https://stellar.expert/explorer/testnet/tx/3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc); Fast burn [`0x880219d93b6e2f02b3ea83417363349d2df709a2ed7c1b25775e951e34105148`](https://sepolia.etherscan.io/tx/0x880219d93b6e2f02b3ea83417363349d2df709a2ed7c1b25775e951e34105148) -> [`4f3db6847737caf30be3cddeea7683cfe9f79cd162590cef6da96a4501d51763`](https://stellar.expert/explorer/testnet/tx/4f3db6847737caf30be3cddeea7683cfe9f79cd162590cef6da96a4501d51763)
- **`L03` Outbound `COMPLETED` (`1.0000000 USDC`):** Dispatch [`fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a`](https://stellar.expert/explorer/testnet/tx/fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a) -> `receiveCctp` [`0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e`](https://sepolia.etherscan.io/tx/0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e) -> `execute` [`0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1`](https://sepolia.etherscan.io/tx/0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1) -> `withdraw` [`0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f`](https://sepolia.etherscan.io/tx/0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f)
- **`L04` Over-cap recovery `RECLAIMED` (`2.0000000 USDC`):** Dispatch [`dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7`](https://stellar.expert/explorer/testnet/tx/dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7) -> `receiveCctp` [`0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf`](https://sepolia.etherscan.io/tx/0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf) -> `execute` rejected to `RECOVERABLE` [`0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832`](https://sepolia.etherscan.io/tx/0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832) -> beneficiary `reclaim` [`0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc`](https://sepolia.etherscan.io/tx/0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc)
- **`L05` Negative enforcement:** three read-only Soroban simulations (`--send=no`) against active policy version 4 returned `Contract, #6` (Amount dust), `#7` (Budget, minimum below floor) and `#8` (Approval, unapproved reserve); none exercises the `per_intent` cap. Paired with the L1 reverted transactions below.
- **`L06` LayerZero OFT V2 (`0.1000000 ORBLZ` = `1000000` atomic -> `100000` minted):** Dispatch [`8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28`](https://stellar.expert/explorer/testnet/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28) ([LayerZero Scan `DELIVERED`](https://testnet.layerzeroscan.com/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28)) -> Executor `lzReceive` [`0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8`](https://sepolia.etherscan.io/tx/0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8)
- **`L07` Axelar ITS (`1.000000 ORBAX` burned -> `1000000` minted):** Dispatch [`a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8`](https://stellar.expert/explorer/testnet/tx/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8) ([Axelarscan](https://testnet.axelarscan.io/gmp/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8)) -> Sepolia mint [`0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3`](https://sepolia.etherscan.io/tx/0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3)
- **`L08` API and reconciliation walkthrough** against the public testnet (see [evidence/lead/live/L08.json](evidence/lead/live/L08.json) for its stated limitations).
- **Adversarial L1 `FAILED` enforcement:** duplicate `OrbitraVault.receiveCctp` [`0x65dab2fb...`](https://sepolia.etherscan.io/tx/0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4) and non-endpoint `OrbitraTestOFT.lzReceive` [`0xe587f540...`](https://sepolia.etherscan.io/tx/0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299) reverted on Sepolia (`status 0x0`).

Evidence JSON for each case lives in `evidence/lead/live/`. Every proof is testnet; none is a mainnet or real-value claim.

## 16. Security model and limitations

- **Authority is on-chain.** PostgreSQL and the indexer never create spend permission or fabricate receipt.
- **Humans authorize.** Agents propose; approvers sign the exact intent digest; the proposer cannot approve its own intent.
- **Replay protection:** nonce and digest tracking on Stellar and `usedNonce`/`usedDigest` on the vault.
- **Trust assumptions:** Circle attesters, LayerZero and Axelar infrastructure, Stellar and Sepolia RPC providers.
- **Known limits:** single test admin key controls the shared testnet policy contract (`L01`); unaudited; recovery only on one route; LayerZero and Axelar use test tokens; amounts must satisfy 7-to-6 decimal precision (`gross % 10 == 0`); features on the unmerged `integration/r3` branch (wallet picker, organization invites) are not documented here as shipped.

Read [docs/SECURITY.md](docs/SECURITY.md) and [docs/LIMITATIONS.md](docs/LIMITATIONS.md).

## 17. Developer quickstart and integration

Prerequisites: Rust `1.100.1` with target `wasm32v1-none`; Node `v22.22.0` and `pnpm` `10.32.1`; Python `3.14`; Foundry `1.5.1` and `solc` `0.8.30`; PostgreSQL `17.10+` or Docker; `jq` and `gitleaks`.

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

Use the API from code with the in-repo SDKs (`@orbitra/sdk` is private and not published to npm) or the example clients in [examples/](examples/README.md) (`health`, `routes`, `quickstart`, `inspect`). Build Soroban WASM with `cargo build --release --target wasm32v1-none --locked --offline -p orbitra-treasury-policy -p orbitra-soroban-cctp -p orbitra-soroban-layerzero -p orbitra-soroban-axelar`. Live harnesses are in [scripts/testnet/README.md](scripts/testnet/README.md).

Guides: [docs/INTEGRATION.md](docs/INTEGRATION.md), [docs/TESTING.md](docs/TESTING.md).

## 18. Roadmap, contribution and licensing

Roadmap with explicit non-commitments: [docs/ROADMAP.md](docs/ROADMAP.md). Contributions: [CONTRIBUTING.md](CONTRIBUTING.md). Security reports: [SECURITY.md](SECURITY.md). Change history: [CHANGELOG.md](CHANGELOG.md).

Licensed under [LICENSE](LICENSE). See [NOTICE](NOTICE) for third-party and dependency notices.

## Repository layout

- `contracts/stellar/`: Soroban contracts (`treasury-policy`, `rail-cctp`, `rail-layerzero`, `rail-axelar`)
- `contracts/external/`: Solidity (`OrbitraVault`, `ReferenceDeposit`, `OrbitraTestOFT`)
- `crates/`: domain, settlement reducer, rail clients, `orbitra-api`, `orbitra-indexer`, `orbitra-sdk`, `orbitra-agent`
- `packages/`: `@orbitra/generated-types`, `@orbitra/sdk`
- `apps/web/`: Next.js web console, docs portal and marketing site
- `migrations/`, `spec/`, `config/`, `scripts/`, `evidence/`, `docs/`, `examples/`

## Documentation index

[Product](docs/PRODUCT.md) | [Use cases](docs/USE_CASES.md) | [User guide](docs/USER_GUIDE.md) | [Treasury policies](docs/TREASURY_POLICIES.md) | [Agent delegation](docs/AGENT_DELEGATION.md) | [Supported routes](docs/SUPPORTED_ROUTES.md) | [Settlement](docs/SETTLEMENT.md) | [Recovery](docs/RECOVERY.md) | [Architecture](docs/ARCHITECTURE.md) | [Integration](docs/INTEGRATION.md) | [Demo](docs/DEMO.md) | [Security](docs/SECURITY.md) | [Limitations](docs/LIMITATIONS.md) | [Testing](docs/TESTING.md) | [Roadmap](docs/ROADMAP.md)
