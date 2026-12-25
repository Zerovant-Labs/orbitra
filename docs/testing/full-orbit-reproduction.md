# Full Orbit T01 to T11: independent reproduction

- Commit tested: `01d416c05c30f54d01f511a4633ee38d96559286` (branch `fo2/repro`).
- Date: 26 December 2026.
- Scope: LOCAL and recorded testnet fixtures only. No signing, transactions, deployment or live provider reads.
- Method: only the tests that prove each case were run, selected by name or file. No whole suite was run.

## Verdicts

| Test | LOCAL and fixtures | Recorded testnet | Wallet extension | Deployed |
|---|---|---|---|---|
| T01 under cap | PASS | PASS (`applied` fixture) | NOT RUN | NOT RUN |
| T02 F1 replay | PASS | PASS | n/a | NOT RUN |
| T03 prevention | PASS | n/a | NOT RUN | NOT RUN |
| T04 policy and quote | PASS | n/a | NOT RUN | NOT RUN |
| T05 evidence mismatch | PASS | n/a | n/a | NOT RUN |
| T06 partial evidence | PASS | n/a | n/a | NOT RUN |
| T07 time | PASS | NOT RUN | NOT RUN | NOT RUN |
| T08 concurrency | PASS (by component) | n/a | n/a | NOT RUN |
| T09 access | PASS | n/a | NOT RUN | NOT RUN |
| T10 route boundaries | PASS | n/a | n/a | NOT RUN |
| T11 reproducibility | PARTIAL | n/a | NOT RUN | NOT RUN |

T01 overall is PARTIAL: the matrix asks for a real browser wallet run when authorized, and none was authorized here.

## Runs

| Run | Command | Result |
|---|---|---|
| R1 Rust | `cargo test --locked -p orbitra-api -p orbitra-settlement -p orbitra-rail-cctp -p orbitra-rail-axelar -p orbitra-rail-layerzero -p orbitra-treasury-policy -p orbitra-sdk -- <names below>` | api 36, settlement 4, cctp 3, axelar 4, layerzero 3, policy 6, sdk 1 passed; 0 failed. Includes 2 temporary probes. |
| R2 API, PostgreSQL 17 | `cargo test --locked -p orbitra-api -- --ignored --test-threads=1 live_pg_r3_unknown_submission live_pg_tx04 live_pg_b05_set01 live_pg_b08_cancel_needs live_pg_a68_share` | 5 passed, 0 failed |
| R3 indexer, PostgreSQL 17 | `cargo test --locked -p orbitra-indexer -- --ignored --test-threads=1 live_pg_obs_rejected_deposit live_pg_obs_reclaim live_pg_aud12` | 4 passed, 0 failed |
| R4 contracts | `forge test --match-path 'tests/e02/E02-{B,INV,BOUND}.t.sol' --match-test '<vault cap, timeout, reclaim and reentrancy names>'` | 14 passed, 0 failed (3 fuzz tests, 256 runs each) |
| R5 web | `node --experimental-strip-types --test tests/e08/settlement.spec.ts tests/e08/verify-tx.spec.ts` | 18 passed, 0 failed |
| R6 TS SDK | `node --experimental-strip-types --test test/settlement.test.ts test/parity.test.ts test/verify.test.ts` (in `packages/sdk`) | 10 passed, 0 failed |
| R7 example | `node --experimental-strip-types --test examples/typescript/settlement.test.ts` | 3 passed, 0 failed |
| R8 fixtures | `python3 -I spec/fixtures/public-settlement/check.py` | `recovered-rejection` and `applied` ok |
| R9 schema and RLS | `ORBITRA_RUN_LIVE_PG_TESTS=0 ORBITRA_PG_PORT=5445 bash scripts/test-db.sh` | 107/107 tables with forced RLS, cross-tenant probe passed |
| R10 clean browser | `pnpm install --frozen-lockfile`, `pnpm --filter @orbitra/web build` (TESTNET), then a temporary headless Chromium script against `next start` | 8 checks passed, 0 failed |

R1 names: `public_settlement::`, `t03_over_capacity`, `deposit_capacity_classifies`, `testnet_requires_live_quote`, `agent_role_may_propose`, `recovery_routes_and_vault_guards`, `gov_10_foreign_org`, `t_020_auth_roles`, `evd_13_share_strips`, `b2b_16_identical`, `b2b_05_finance_decisions`, `b2b_05_accept`, `b2b_13_cancel`, `t_022_cancellation`, `t_023_full_api`, `risk11_soroban`, `gov09_each`, `risk_14_stale`, `t009_recovery_claim`, `capacity_rejection_15`, `rel_05_concurrent`, `t_006_duplicate`, `t_012_rejects`, `set09_rejects`, `set01_single`, `f05_gmp_status`, `t019_distinguishes`, `t016_delivered`, `missing_foreign_or_duplicate`, `unfinalized_or_reorged`, `host_refusals`, `host_missing_or_foreign`, `t004_pause`, `t005_dispatch`, `a12_agt04`, `shared_parity`.

## Proof per case

| Test | Evidence |
|---|---|
| T01 | R4 `testOneUsdcDepositAndWithdraw`: one deposit of the exact net, `reclaim` reverts after it. R1 `host_refusals_...` burns once. R1 and R5 applied fixture. |
| T02 | R1 `t02_recorded_drill...` and `t02_log_noise...`; R8; R5 "a repeated log changes no total". |
| T03 | R1 `t03_over_capacity...`: cap - 1 and cap accepted, cap + 1 and 1.50 refused with no intent and no preparation, straddle and unread return 503. R5 capacity boundaries. |
| T04 | R1 `testnet_requires_live_quote...` (role 403), `host_refusals_...` (quorum, payee), `gov09_each_stale...` (policy, quote, recipient), `risk11_soroban...`, `t004_pause...` (superseded version). Probe B. |
| T05 | R1 `t05_mismatched_evidence_never_verifies` (11 tamper cases); R6 parity cases; probe A (destination and source domain, amount, fee, sender, both Horizon amounts, short reclaim transfer: none returned COMPLETE). |
| T06 | R1 `t06_*`, `unfinalized_or_reorged...`, `risk_14_stale...`; R10: a failed live read shows "Settlement receipt unavailable", no recorded figures, and the replay stays offered. |
| T07 | R4 refuses at +86,399 and allows at +86,400; `testOtherRevertsGrantNoEarlyReclaim`; `capacity_rejection_15...`; R2 `live_pg_b08_cancel...` rights at both seconds. |
| T08 | R2 unknown submission survives restart, concurrent broadcast has one winner, replay credits zero; R3 reclaim closes once; R4 reclaim versus execute pays once; R1 `rel_05`, `t_006`, `b2b_16`, `b2b_05` double use. |
| T09 | R1 `gov_10`, `t_020`, `evd_13`, `b2b_05` own-acceptance; R2 `a68` share expiry and revoke; R4 only the beneficiary acts; R9. The public handler takes no database input. |
| T10 | R1 `recovery_routes_..._cctp_outbound_only`, `f05`, `t019`, `t016`; R10 unsupported hash keeps the single-transaction lookup. |
| T11 | R5 to R8 and R10. Rust and TypeScript SDKs pass the same parity cases. See gaps. |

Probe A and probe B were temporary tests appended to `tests/e06/public_settlement.rs` and `tests/e01/E01-H.rs`, run in R1 and then removed. Probe B: after approval a swapped source token returned `Route` and a swapped destination token `State`; a held version 1 intent dispatched after version 2 was activated returned `Version`, balance unchanged.

## Defect

**Low: a second log at the same position silently replaces the reported transaction hash.** `crates/api/src/public_settlement.rs:502-508` flags a repeated `(block, logIndex)` only when `topics` or `data` differ, not `transactionHash`, and the later entry wins. Probe A: a second `Rejected` log with another transaction hash still returned `COMPLETE`. `Rejected` and `Applied` hashes are never checked against a receipt, so the published attempt link would be the substituted one. Totals do not change. It needs an inconsistent RPC. Funding and reclaim logs in the same situation returned `UNAVAILABLE`. Suggested fix: include `transactionHash` in the comparison.

## Release checks that fail

| Command | Result |
|---|---|
| `node scripts/verify-evidence-r3.mjs` | exit 1: 13 missing records `L-R3-01` to `L-R3-13` |
| `node scripts/proof-matrix.mjs verify` | exit 1: `RELEASE_STOP` and `QUARANTINE_SIGNING` digest mismatches |

`node scripts/verify-evidence.mjs` (20/20), the three `verify-evidence-r3*.test.mjs` files (8 passed) and `git diff --check` passed. Under the release procedure, live signing stays blocked while these two fail.

## Gaps and not reproduced

- No real wallet extension run, assisted execution, live testnet read, or deployed candidate check.
- External explorer links were not opened. R10 only checked that the five rendered links carry the fixture hashes.
- The Cargo target directory is shared and warm, so the Rust build was not from scratch.
- Whole suites, `pnpm typecheck` and the full browser end-to-end run were not run.
- T05 "wrong network": no repository test names it, and the public receipt never asks the RPC for its chain id. It relies on operator-configured hosts and the pinned vault addresses.
- T07: the public receipt test asserts that `eligibility.reclaimAt` is a string, not that it equals funding time plus 86,400 seconds.
- T08: no single end-to-end test spans restart, two executors and payout. The claim rests on component tests.
