# Architecture Decisions (R3)

> **Environment and status:** Testnet-only (`stellar:testnet` and Sepolia `eip155:11155111`). Unaudited. Test assets only (`USDC` testnet, `ORBLZ`, `ORBAX`). Decisions below match the R3 architectural decision record and verified official primary sources verified on 2026-12-19.

## Decision Summary

| ID | Title | Status | Scope |
| --- | --- | --- | --- |
| `ADR-R3-01` | Reuse locked cryptographic crates for SEP-10 and EIP-4361 verification | `implemented` | `crates/api` auth |
| `ADR-R3-02` | Dedicated contract instances per isolated treasury | `implemented_partial` | Soroban `CreateContractV2` + indexer auto-discovery |
| `ADR-R3-03` | Strict `TESTNET` fail-closed runtime boundaries | `implemented` | `crates/api`, `apps/web` |
| `ADR-R3-04` | Multi-wallet stack pinned to verified npm releases (`SE-R3-01`) | `implemented_with_narrowed_scope` | `apps/web` `/app` wallet layer |
| `ADR-R3-05` | Single Markdown source for documentation | `implemented` | `apps/web`, `docs/` |
| `ADR-R3-06` | Canonical asset and route precision table in web UI | `implemented` | `apps/web` formatting & checks |
| `ADR-R3-07` | Partner ember + light visual redesign applied cleanly after functional R3 closures | `implemented` | `apps/web` CSS & components |

## `ADR-R3-01`: Reuse Locked Cryptographic Crates for SEP-10 and EIP-4361 Verification

- **Status:** `accepted`
- **Context:** `crates/api` lacks live SEP-10 XDR Ed25519 signature verification and EIP-4361 SIWE EIP-191 secp256k1 recovery, and `random_32` in `auth.rs` uses `RandomState` instead of an OS CSPRNG.
- **Decision:** Wire the already locked crates in `Cargo.lock` directly into `crates/api` with zero new Rust crate downloads:
  - `ed25519-dalek` `3.0.0`
  - `k256` `0.13.4`
  - `sha3` `0.10.9`
  - `getrandom` `0.2.17`
  - `stellar-strkey` `0.0.13`
  - `stellar-xdr` `25.0.0`
- **Consequences:** Avoids supply-chain churn and offline build failures while replacing stub proof paths and weak randomness with real Ed25519, secp256k1, and OS CSPRNG primitives.

## `ADR-R3-02`: Dedicated Contract Instances per Isolated Treasury

- **Status:** `proposed_for_w2`
- **Context:** Existing `rail-cctp`, `rail-layerzero`, and `rail-axelar` Soroban contracts bind a single `treasury` address inside `__constructor`. Reusing one rail adapter across multiple isolated treasuries is not possible without changing the constructor contract.
- **Decision:** Isolate each treasury by deploying a dedicated `TreasuryPolicy` and bound rail instance set under a new R3 manifest epoch. Preserve the historical R2.1 `L01..L08` deployments unchanged.
- **Consequences:** Keeps R2.1 evidence intact and avoids shared-rail cross-treasury coupling, at the cost of deploying one contract set per isolated treasury. Live R2.1 rail bytecode also predates the local `UsedDigest(BytesN<32>)` replay-map update; fresh R3 deployments pick it up automatically.

## `ADR-R3-03`: Strict `TESTNET` Fail-Closed Runtime Boundaries

- **Status:** `accepted`
- **Context:** In `TESTNET`, `auth.rs` defaulted missing `ORBITRA_ORIGIN` to `http://localhost:3000`, `client.ts` hydrated fixture arrays and spread `orbitra.local.workspace.v1` from `sessionStorage`, and `health.rs` hardcoded `indexer_lag_secs: 0` and `cursor_gap_detected: false`.
- **Decision:**
  - Reject missing or `localhost` `ORBITRA_ORIGIN` when running in `TESTNET`.
  - Forbid reading or writing `orbitra.local.workspace.v1` in `sessionStorage` when running in `TESTNET`.
  - Start all `WorkspaceState` collections empty in `TESTNET` until fetched from the backend.
  - Report real indexer checkpoint lag or a degraded health status rather than hardcoded `0`/`false`.
- **Consequences:** Eliminates stale browser state, silent localhost origin fallbacks, and misleading health output during testnet evaluation.

## `ADR-R3-04`: Multi-Wallet Stack Pinned to Verified npm Releases

- **Status:** `accepted_with_scope_exception`
- **Context:** Orbitra needs real non-custodial signing for Stellar Testnet and Sepolia without unverified dependencies.
- **Decision:**
  - Pin `@creit.tech/stellar-wallets-kit` `2.8.0` (Freighter, xBull, Hana/Albedo modules on `WalletNetwork.TESTNET`, `"Test SDF Network ; September 2015"`). Note: `next` (`3.0.0-beta.1`) is excluded.
  - Pin `@stellar/stellar-sdk` `17.5.0`.
  - Use minimal EIP-6963 + EIP-1193 discovery for EVM wallets on Sepolia.
  - Individual browser wallet signing still requires live browser verification.

### Scope Exception (`SE-R3-01`, Narrowed)

In `integration/r3`, Stellar inside `/app` supports Varial (formerly Freighter), xBull, Hana, Albedo, LOBSTR, and lazy-loaded Stellar WalletConnect QR (when `NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID` is configured). EVM Sepolia remains scoped under `SE-R3-01` to browser EIP-6963 wallets (`MetaMask`, `Rabby`, `Coinbase Wallet`) without mobile EVM WalletConnect QR.

## `ADR-R3-05`: Single Markdown Source for Documentation

- **Status:** `proposed_for_w7`
- **Context:** `apps/web/src/docs.ts` currently duplicates 2,279 lines of documentation inline instead of reading from `docs/`.
- **Decision:** Replace inline duplication with sanitized `react-markdown` `10.1.0` + `remark-gfm` `4.0.1` (no executable MDX), reading directly from `docs/` and mapping relative GitHub links to web routes at build time.
- **Consequences:** Keeps GitHub Markdown and the in-app documentation portal synchronized without executing untrusted MDX.

## `ADR-R3-06`: Canonical Asset and Route Precision Table in Web UI

- **Status:** `accepted`
- **Context:** `apps/web/src/controls.tsx` assumed 7 decimals for `ORBAX` (actual: 6), ran `hasSeventhDigitDust` unconditionally, and drew a 2% bar for zero balances.
- **Decision:** Derive decimals, symbol, and 7-to-6 dust checks directly from [route-matrix.yaml](../../spec/route-matrix.yaml):
  - `USDC`: Stellar `7`, Sepolia `6` (reject seventh-digit dust)
  - `ORBLZ`: Stellar `7`, Sepolia `6` (reject seventh-digit dust)
  - `ORBAX`: Stellar `6`, Sepolia `6` (exact; no 7-to-6 dust rule)
  Never guess `ORBLZ` for unknown assets and never render non-zero bars for zero balances.
- **Consequences:** Aligns UI validation with on-chain and route-matrix decimal rules across all 4 directed routes.

## `ADR-R3-07`: Defer Visual Theme Overhaul Until Functional R3 Slices Complete

- **Status:** `accepted`
- **Context:** Visual restyling during functional hardening creates unnecessary diff churn.
- **Decision:** Keep the existing ember + dark `theme.css` untouched until functional R3 implementation finishes.
- **Consequences:** Keeps review diffs focused on authentication, isolation, wallet adapters, precision, and live verification.

## Related Documents

- [README.md](./README.md)
- [system.md](./system.md)
- [trust-boundaries.md](./trust-boundaries.md)
- [contract-interfaces.md](./contract-interfaces.md)
