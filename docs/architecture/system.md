# System Architecture

> **Environment and status:** Testnet-only (`stellar:testnet` and Sepolia `eip155:11155111`). Unaudited. Test assets only (`USDC` testnet, `ORBLZ`, `ORBAX`). Deployed contract addresses referenced here are historical R2.1 `L01..L08` testnet deployments; R3 changes noted below are pending unless explicitly marked as landed in the R3 engineering baseline.

Orbitra separates off-chain coordination (quoting, auth sessions, indexing, ledger accounting, UI) from on-chain authorization (`TreasuryPolicy` and rail adapters). External bridge protocols move tokens and emit delivery evidence; Orbitra verifies source and destination state independently via chain RPCs and provider status APIs.

## High-Level Topology

```mermaid
flowchart LR
  subgraph client["Client Layer"]
    browser["Browser UI (apps/web)"]
    wallets["Stellar & EVM Wallets"]
  end

  subgraph app["Application & Persistence (VPS)"]
    proxy["Next.js Proxy (/api/v1/[...path])"]
    api["Rust API (crates/api)"]
    idx["Indexer Daemon (crates/indexer)"]
    pg[("PostgreSQL (34 RLS tables + 3 views)")]
  end

  subgraph stellar["Stellar Testnet (stellar:testnet)"]
    policy["TreasuryPolicy (Soroban)"]
    rcctp["rail-cctp"]
    rlz["rail-layerzero"]
    rax["rail-axelar"]
    stext["External Protocols (CCTP d27 / LZ 40600 / Axelar)"]
  end

  subgraph sepolia["Sepolia Testnet (eip155:11155111)"]
    vault["OrbitraVault"]
    refdep["ReferenceDeposit (86,400s timelock)"]
    oft["OrbitraTestOFT (ORBLZ)"]
    itsasset["ORBAX Interchain Asset"]
    evext["External Protocols (CCTP d0 / LZ 40161 / Axelar)"]
  end

  subgraph ext["External RPCs & Status APIs"]
    srpc["Soroban Testnet RPC"]
    erpc["Sepolia Public RPC"]
    iris["Circle Iris Sandbox"]
    lzscan["LayerZero Scan Testnet"]
    axscan["Axelarscan Testnet"]
  end

  browser --> wallets
  browser --> proxy
  proxy --> api
  api --> pg
  idx --> pg
  api --> srpc
  api --> erpc
  api --> iris
  api --> lzscan
  api --> axscan
  idx --> srpc
  idx --> erpc
  idx --> iris
  idx --> lzscan
  idx --> axscan
  wallets --> srpc
  wallets --> erpc
  policy --> rcctp
  policy --> rlz
  policy --> rax
  rcctp --> stext
  rlz --> stext
  rax --> stext
  stext --> evext
  evext --> vault
  evext --> refdep
  evext --> oft
  evext --> itsasset
```

## Component Responsibilities

| Component | Repository Path | Role | R2.1 vs R3 Status |
| --- | --- | --- | --- |
| Web frontend | `apps/web` | Operator, admin, auditor, and public read-only dashboard; wallet signing flow | Initial state resets `role: "PUBLIC"`, disconnected flags, and empty `treasuries` in `TESTNET`. Remaining fixture hydration and `sessionStorage` spread are pending removal (`ADR-R3-03`); multi-wallet adapters pending (`ADR-R3-04`); `docs.ts` replacement pending (`ADR-R3-05`); precision table pending (`ADR-R3-06`). Ember + dark `theme.css` stays unchanged until functional R3 slices finish (`ADR-R3-07`). |
| Next.js API proxy | `apps/web/src/upstream.ts`, `apps/web/app/api/v1/[...path]/route.ts` | Forwards `/api/v1/*` requests to `crates/api` | Enforces 64 KiB body cap, 15s timeout, `204`/`304` handling, and path traversal rejection. |
| API service | `crates/api` | 48 H-tier endpoints across 43 `.route(` declarations (5 chained `get/post` paths); auth, policy, quotes, intents, reports, health | `ORBITRA-LOCAL-PROOF-V1` rejected outside `Mode::Local`; session cookie redaction active; `pg_advisory_lock(7421901)` enabled. Pending: real SEP-10/SIWE HTTP verification and OS CSPRNG (`ADR-R3-01`), fail-closed `ORBITRA_ORIGIN`, real health lag metrics, and eliminating synthetic `derive_contract_strkey`/`XDR:*` paths and mutate-before-PG ordering. |
| Indexer daemon | `crates/indexer` | Polls chain RPCs and provider APIs, enforces balanced ledger postings, dead-letters failing outbox jobs | Uses `SET LOCAL ROLE orbitra_runtime`, RFC3339 timestamps, `DAEMON_MAX_ATTEMPTS = 8`, and balanced ledger validation (`debit != credit`, unique `posting_key`, signed bucket sum == 0). |
| Rail clients | `crates/rail-cctp`, `crates/rail-layerzero`, `crates/rail-axelar` | Provider-specific RPC validation, message lookup, and destination chain checks | Fail-closed RPC checks and destination chain checks landed in baseline delta. |
| PostgreSQL | `migrations/` | Tenant-isolated storage with `FORCE ROW LEVEL SECURITY` | 34 baseline RLS tables (`0001_foundation.sql`) + 3 verified projection views (`0002_projection.sql`) + R3 additive migrations `0003`-`0005` planned/in progress. |
| Stellar contracts | `contracts/stellar/treasury-policy`, `contracts/stellar/rail-{cctp,layerzero,axelar}` | On-chain policy enforcement, budget holds, approvals, delegation, rail dispatch | Deployed R2.1 IDs live on testnet. Rail contracts bind a single `treasury` in `__constructor`; local source adds `UsedDigest(BytesN<32>)` with TTL extension (live R2.1 bytecode predates it). Per-treasury contract isolation proposed under `ADR-R3-02`. |
| Sepolia contracts | `contracts/external/` (`OrbitraVault`, `ReferenceDeposit`, `OrbitraTestOFT`, `ORBAX`) | Destination vault, recoverable deposit escrow (86,400s timelock), test OFT/ITS assets | Deployed R2.1 IDs live on Sepolia. Local `OrbitraTestOFT.sol` includes `processedNonces[srcEid][sender][nonce]`. |

### API Boundary Notes

- `crates/api/src/main.rs` registers 48 H-tier endpoints across 43 `.route(` declarations (5 paths chain `get` and `post`).
- 3 P-tier webhook endpoints are intentionally absent (returning HTTP `404`), matching the ungranted `orb_webhook_subscription` and `orb_delivery_attempt` tables in [data-model.md](./data-model.md).
- VPS deployment (`https://orbitra.79-137-204-191.nip.io`) runs non-root `orbitra` systemd units, PostgreSQL role `orbitra_app` (`NOSUPERUSER`, `NOBYPASSRLS`), and daily backup cron with dump checksum verification.

## Testnet Runtime Endpoints

From [testnet.manifest.json](../../config/testnet.manifest.json) (`mode: "TESTNET"`, `revision: "R2.1"`):

| Service | URL |
| --- | --- |
| Soroban Testnet RPC | `https://soroban-testnet.stellar.org` |
| Sepolia RPC | `https://ethereum-sepolia-rpc.publicnode.com` |
| Circle Iris Sandbox | `https://iris-api-sandbox.circle.com` |
| LayerZero Scan Testnet | `https://scan-testnet.layerzero-api.com` |
| Axelarscan Testnet | `https://testnet.api.axelarscan.io` |

## Supported Routes: 4 Directed Routes Across 3 Rails

All 4 routes operate in `EXACT_IN` mode on `TESTNET` with `quoteSeconds: 120`, `delayMinutes: 30`, and no automatic fallback after source dispatch.

| Route ID | Provider | Direction & Provider IDs | Asset & Decimals (Src / Dst) | Atomic Bounds (Min / Max) | Operation | Recovery | Spec Evidence / Enabled |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `cctp-stellar-sepolia-usdc-v1` | `CCTP_V2` | `stellar:testnet` (domain `27`) -> `eip155:11155111` (domain `0`) | `USDC` (`7` / `6`, reject dust) | `10` / `20,000,000` | `TRANSFER_AND_ACTION` | `true` (86,400s timelock on `ReferenceDeposit` only) | `DOC_VERIFIED` / `false` (blocker `B01`) |
| `cctp-sepolia-stellar-usdc-v1` | `CCTP_V2` | `eip155:11155111` (domain `0`) -> `stellar:testnet` (domain `27`) | `USDC` (`6` / `7`, reject dust) | `1` / `3,000,000` | `TRANSFER` | `false` | `DOC_VERIFIED` / `false` (blocker `B01`) |
| `oft-stellar-sepolia-orblz-v1` | `LZ_OFT_V2` | `stellar:testnet` (EID `40600`) -> `eip155:11155111` (EID `40161`) | `ORBLZ` (`7` / `6`, reject dust) | `10` / `10,000,000` | `TRANSFER` | `false` | `UNVERIFIED` / `false` (blocker `B02`) |
| `its-stellar-sepolia-orbax-v1` | `AXELAR_ITS` | `stellar:testnet` (`stellar-2026-q1-2`) -> `eip155:11155111` (`ethereum-sepolia`) | `ORBAX` (`6` / `6`, exact) | `1` / `1,000,000` | `TRANSFER` | `false` | `UNVERIFIED` / `false` (blocker `B03`) |

> **Spec vs manifest note:** [route-matrix.yaml](../../spec/route-matrix.yaml) marks each static route entry `enabled: false` with blockers `B01`-`B03` pending live verification gates. [testnet.manifest.json](../../config/testnet.manifest.json) lists all 4 route IDs in `routesEnabled` for the historical R2.1 testnet environment. Do not treat a route entry or testnet deployment as mainnet-ready or audited.

## Unsupported Capabilities and Scope Exception

- No mainnet deployments, exact-output quoting, automatic cross-rail fallback, or arbitrary destination contract execution.
- Recovery applies exclusively to `ReferenceDeposit` escrow on `cctp-stellar-sepolia-usdc-v1` after the 86,400s timelock expires. Orbitra does not claim general bridge reversal.
- WalletConnect / mobile QR wallet pairing is an owner-approved scope exception (not shipped; no Reown/WalletConnect `projectId` available). See [decisions.md](./decisions.md).

## Related Documents

- [trust-boundaries.md](./trust-boundaries.md)
- [settlement-sequences.md](./settlement-sequences.md)
- [data-model.md](./data-model.md)
- [contract-interfaces.md](./contract-interfaces.md)
- [decisions.md](./decisions.md)
