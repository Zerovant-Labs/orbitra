# Full Orbit task register

Public testnet; unaudited; test assets only. Base `da075ac` on `integration/full-orbit` (product code equals `main` `6f08401`). Opened 2026-12-25T17:07Z. The coordinator owns this file after merge.

States: `OPEN`, `ACTIVE`, `BLOCKED`, `VERIFIED`, `DEFERRED`. Nothing is `VERIFIED` until it has test output at a named SHA and a reviewer who is not the author. No pushes, deployments, signing or testnet transactions are authorised for these forks.

| ID | Work | State | Evidence | Open item |
|---|---|---|---|---|
| F0 | Baseline, eligibility, doc reconciliation | BLOCKED | `docs/FULL_ORBIT_DISCLOSURE.md` | Official rules not readable (captcha); Build Your Bridge entry unconfirmed |
| F1 | Reference case and contract | ACTIVE | `spec/fixtures/public-settlement/check.py` passes | Reviewer not assigned |
| F2 | Public settlement receipt | ACTIVE | API tests; live read-only run of the drill and applied cases; independent review findings fixed | Not deployed; reorg, 429, Iris outage untested; live logs fade after about 20 h |
| F3 | Stop impossible deposits before the burn | ACTIVE | T03, T04 tests; independent review findings fixed | Never read against the real deposit contract; capacity gate not tried in a signed-in browser |
| F4 | Recovery, accounting and restart | ACTIVE | T07, T08 tests; reclaim-before-claim and inbound double-burn fixes | Burn guard is per intent; LayerZero replay guard is ineffective (contract review needed) |
| F4a | Recovery view reads one vault only | ACTIVE | `apps/web/test/recovery-model.test.mjs` | Signed-in screen not exercised |
| F5 | Response contract, consumer, SDK parity | ACTIVE | Consumer and TS/Rust parity tests | No SDK method fetches the endpoint |
| F6 | Judge experience | ACTIVE | Web tests; headless browser and axe checks | Not rehearsed or timed |
| F7 | Validate the market claim | BLOCKED | Kit in `docs/testing/f7-study.md`; no sessions run | Owner recruits people |
| F8 | Safe on Sepolia (stretch) | DEFERRED | not attempted | |
| F9 | Prove the candidate, hand off | OPEN | See integrated checks below | T01 real wallet run needs operator authorisation; release seals are stale |

## Integrated checks at `46310ed`, 26 December (local only)

| Check | Result |
|---|---|
| `cargo test --workspace --locked` | 608 passed, 0 failed, 92 ignored |
| Postgres `live_pg` tests (API, indexer) | 91 passed |
| `clippy -D warnings`, `cargo fmt --check` | clean |
| `forge test` | 42 passed |
| web build; web tests | pass; 49 + 139 |
| typecheck, SDK, evidence and schema checks | pass |
| `verify-evidence-r3.mjs`, `proof-matrix.mjs verify` | fail, as on `main` `6f08401` |

No row is `VERIFIED`: no independent reproduction of T01 to T11 has been done.
