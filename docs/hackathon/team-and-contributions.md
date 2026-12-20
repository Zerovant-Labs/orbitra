# Team and Contributions

## Organization

- **Organization:** Zerovant Labs
- **Individual contributor names and personal contact details:** Not listed in the verified repository sources read for this package. Add only owner-confirmed names, roles, and public handles directly in the DoraHacks submission form.

## Repository Technical Tracks

All modules below correspond to the layout documented in [README.md](../../README.md) and the R3 status delta in the R3 engineering baseline.

| Track / Path | Scope | Current Evidence State |
|---|---|---|
| `contracts/stellar/` | Soroban contracts: `treasury-policy` (`pin_wasm`/`upgrade`/`rollback`/`set_rails`), `rail-cctp`, `rail-layerzero`, `rail-axelar` | R2.1 deployed (`L01`-`L07`); `UsedDigest` source added, not yet redeployed to live R2.1 addresses |
| `contracts/external/` | Sepolia Solidity contracts: `OrbitraVault`, `ReferenceDeposit`, `OrbitraTestOFT`, `ORBAX` harness | R2.1 deployed (`L01`-`L07`); `processedNonces` added to `OrbitraTestOFT.sol` |
| `crates/domain/`, `crates/settlement/`, `crates/rail-common/` | Domain arithmetic, deterministic settlement reducer, canonical wire DTOs | Integrated with `spec/` schema checks |
| `crates/rail-cctp/`, `crates/rail-layerzero/`, `crates/rail-axelar/` | Rail RPC adapters with fail-closed RPC and destination chain checks | Hardened between `91f2ac7` and `9dd6083` |
| `crates/api/`, `crates/indexer/`, `crates/agent/`, `crates/sdk/` | Axum API (48 H endpoints registered across 43 `.route(` calls; 3 P webhooks absent), indexer daemon, bounded agent, Rust SDK | `L08` verified on `orbitra_testnet`; R3 auth/lag/storage gaps open |
| `packages/` | `@orbitra/generated-types` and `@orbitra/sdk` | Rust/TS SDK HTTPS parity verified in `L08` |
| `apps/web/` | Next.js 16 console (`/`, `/app`, `/status`, `/integrations`, `/demo`, `/docs`), upstream proxy (`64 KiB` cap, `15s` timeout) | R3 wallet kit (`L-R3-09`), `ORBAX` decimals, `docs.ts` dedup pending |
| `migrations/` | PostgreSQL 17 schema and `security_invoker` views (`34` forced-RLS tables) | Verified in `L08` |
| `spec/` | Canonical OpenAPI, domain types, transition rules, route matrix, fixtures | Bound to `specDigest` `e031886a...` |
| `scripts/` & `scripts/testnet/` | Doctor, schema checks, coverage audits, DB tests, testnet harnesses | Documented in [README.md](../../README.md) |
| `docs/hackathon/` | DoraHacks submission package (R3 documentation track) | Authored on `integration/r3`; `L-R3-*` left `PENDING` |

## Branch and Baseline Lineage

- Mandate baseline: `91f2ac735a099d4e29848730c1131424b84fa269` (PR #22)
- Historical live proof commit (`L01`-`L08`): `563cc69461721fc04ed391f0e806f5b3ff4a2f8f`
- Active branch base: `integration/r3` cut from `main` at `9dd6083` (PR #23 `d1656bf`, PR #24 `9dd6083`)
