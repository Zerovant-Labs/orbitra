# Full Orbit task register

Public testnet; unaudited; test assets only. Base `da075ac` on `integration/full-orbit` (product code equals `main` `6f08401`). Opened 2026-12-25T17:07Z. The coordinator owns this file after merge.

States: `OPEN`, `ACTIVE`, `BLOCKED`, `VERIFIED`, `DEFERRED`. Nothing is `VERIFIED` until it has test output at a named SHA and a reviewer who is not the author. No pushes, deployments, signing or testnet transactions are authorised for these forks.

| ID | Work | Owner (fork) | Paths | Depends on | Expected result | State | SHA / output / reviewer | Next action |
|---|---|---|---|---|---|---|---|---|
| F0 | Baseline, eligibility, doc reconciliation | docs | `docs/`, `README.md` | - | Claims match handlers; disclosure written | BLOCKED | Official rules not readable (captcha) | Owner reads rules |
| F1 | Freeze reference case and contract | fixtures (contract by coordinator) | `spec/fixtures/public-settlement/` | - | Dated public responses and receipt fixtures | ACTIVE | contract `da075ac` | Capture responses |
| F2 | Public settlement receipt | verifier; view by webui | `crates/api/`, `tests/e06/`, `apps/web/` | F1 | T02, T05, T06 pass from an empty database | ACTIVE | none | Implement |
| F3 | Stop impossible deposits before the burn | preflight; display by webui | `crates/api/`, `crates/domain/`, `crates/agent/` | contract | 1.50 against a 1.00 cap stops before reservation and signing; T03, T04 | ACTIVE | none | Implement |
| F4 | Recovery, accounting and restart | recovery | `crates/settlement/`, `crates/indexer/`, `contracts/external/`, `tests/e02/` | - | T07, T08 pass | ACTIVE | none | Tests first |
| F4a | Recovery view reads one vault only | webui | `apps/web/src/ui/views/recovery-model.ts` | - | Claim read from the treasury's own vault | OPEN | static read, not reproduced | Reproduce |
| F5 | Response contract and one consumer | fixtures | `spec/`, `packages/generated-types/`, `examples/` | F1 | Consumer runs offline on the fixture | ACTIVE | none | Implement |
| F5a | SDK parity `verifySettlement` / `verify_settlement` | - | `packages/sdk/`, `crates/sdk/` | F2 | Both agree on every fixture | DEFERRED | P1 | After F2 |
| F6 | Judge experience | webui | `apps/web/`, `tests/e08/` | F1 | Wallet-free replay; keyboard and mobile checks | ACTIVE | none | Implement |
| F7 | Validate the market claim | docs (preparation); owner (sessions) | `docs/testing/` | F6 | Real consented sessions with raw counts | BLOCKED | no sessions run; contacting people is not authorised | Owner recruits |
| F8 | Safe on Sepolia (stretch) | - | - | F2 to F6 | Fresh two-of-three proof | DEFERRED | not attempted | Cut unless P0 passes |
| F9 | Prove the candidate, hand off | coordinator and independent reviewer | whole candidate | F1 to F6 | T01 to T11 verdicts | OPEN | no reviewer assigned | Assign after merge |

T01 (real browser wallet run) needs operator authorisation and is not assigned.
