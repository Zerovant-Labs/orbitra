# Full Orbit task register

Public testnet; unaudited; test assets only. Base `da075ac` on `integration/full-orbit` (product code equals `main` `6f08401`). Opened 2026-12-25T17:07Z. The coordinator owns this file after merge. Rows updated 2026-12-26 against `465f629` (`integration/full-orbit`) from code, commits and records; no test suite was rerun for this update.

States: `OPEN`, `ACTIVE`, `BLOCKED`, `VERIFIED`, `DEFERRED`. Nothing is `VERIFIED` until it has test output at a named SHA and a reviewer who is not the author. No pushes, deployments, signing or testnet transactions are authorised for these forks.

| ID | Work | State | Evidence | Open item |
|---|---|---|---|---|
| F0 | Baseline, eligibility, doc reconciliation | BLOCKED | `docs/FULL_ORBIT_DISCLOSURE.md` | Official rules not readable (captcha); Build Your Bridge entry unconfirmed |
| F1 | Reference case and contract | ACTIVE | `spec/fixtures/public-settlement/check.py` passes, rerun at `01d416c` ([reproduction](full-orbit-reproduction.md)) | Reviewer not assigned |
| F2 | Public settlement receipt | ACTIVE | API tests; live read-only run of the drill and applied cases at `ba611a4`; reorg, 429 and Iris outage against mock providers (`ba53368`); Sepolia-host check and substituted-log fix (`7f512ba`) | Not deployed; live reorg and live `PENDING`, `AMBIGUOUS`, `CONTRADICTORY` untested; live reads not repeated after `ba611a4`; live logs fade after about 20 h |
| F3 | Stop impossible deposits before the burn | ACTIVE | T03, T04 reproduced at `01d416c`; capacity gate read the real Sepolia deposit contract in a local signed-in browser, scripted wallet, 2026-12-25 ([record](web-verification.md#capacity-gate-recovery-and-inbound-resubmit-2026-12-25-scripted-wallet)); linked-wallet beneficiary rule (`7f512ba`); daily and exposure limits at approval (`919c402`) | Not deployed; no extension wallet; the two later rules have local tests only, no testnet run recorded |
| F4 | Recovery, accounting and restart | ACTIVE | T07, T08 reproduced at `01d416c` (T08 by component); second inbound burn refused in the 2026-12-25 run (`5c128314`); LayerZero replay guard keyed on the intent digest (`67d3013`, `e6db439`), CCTP and Axelar replay keys kept for their full lifetime (`985fd2f`), new rails on testnet | Burn guard is per intent; rail replay refusal not exercised on chain; no independent contract review recorded; the R2.1 rails the public site uses are unchanged |
| F4a | Recovery view reads one vault only | ACTIVE | `apps/web/test/recovery-model.test.mjs`; signed-in screen read the treasury's own vault on 2026-12-25, scripted wallet (`a3cf6f97`) | Nothing signed in that check; not deployed |
| F5 | Response contract, consumer, SDK parity | ACTIVE | Consumer and TS/Rust parity tests | No SDK method fetches the endpoint |
| F6 | Judge experience | ACTIVE | Web tests; headless browser and axe checks | Not rehearsed or timed |
| F7 | Validate the market claim | BLOCKED | Kit in `docs/testing/f7-study.md`; no sessions run | Owner recruits people |
| F8 | Safe on Sepolia (stretch) | DEFERRED | Cut: a Safe cannot be linked, so it cannot be a beneficiary. Sepolia fork test `tests/e02/E02-SAFE.t.sol` (`566b884`); [study](safe-feasibility.md) | Safe beneficiaries are not supported |
| F9 | Prove the candidate, hand off | OPEN | Integrated checks below; [independent reproduction](full-orbit-reproduction.md) of T01 to T11 | T01 real wallet run needs operator authorisation; release seals are stale |

## Integrated checks at `46310ed`, 26 December (local only)

| Check | Result |
|---|---|
| `cargo test --workspace --locked`, plus the 92 database and cost tests it skips by default, run separately | 700 passed, 0 failed |
| `clippy -D warnings`, `cargo fmt --check` | clean |
| `forge test` | 42 passed |
| web build; web tests | pass; 49 + 139 |
| typecheck, SDK, evidence and schema checks | pass |

This table is the run at `46310ed`. It does not cover later commits. The 700 are 608 default tests, 91 PostgreSQL `live_pg` tests and 1 contract cost test (`worst_case_resources_fit_mainnet_limits`, run later on 26 December at the same commit, with the Circle messenger stubbed).

## Independent reproduction

T01 to T11 were [reproduced independently](full-orbit-reproduction.md) on 2026-12-26 at `01d416c`, on LOCAL and recorded testnet fixtures only. T01 and T11 are partial. No wallet extension or deployed candidate was run. Its one low defect (a second log with another transaction hash) was changed in `7f512ba`.

No row is `VERIFIED`: product code changed after `01d416c`, and each row still has open items.
