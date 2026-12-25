# Final pass status

Dated register for base `c6f3806`. Retry and a no-manual-step inbound run were recorded after it ([web verification](web-verification.md)). Current work is in [full-orbit-status.md](full-orbit-status.md).

Recorded 2026-12-24T17:18Z on base `c6f38062d811fcb59f178ea94e4f846890926dd2`. **public testnet; unaudited; test assets only.**

Owners: W1 policy and contracts, W2 settlement and recovery, W3 routes, W4 API, indexer, auth and data, W5 web, W6 integration, docs and release checks. This split is W6's assignment and can be changed by the coordinator. No item is `VERIFIED`: none has new proof and an independent reviewer yet. For every row: lease none, reviewer none, proof link none unless named.

## Baseline

Each command ran by itself on this base (node 22.22.0, `ORBITRA_MODE=LOCAL`, shared cargo lock).

| # | Command | Exit | Result |
|---|---|---|---|
| 01 | `git rev-parse HEAD` | 0 | Passed. |
| 02 | `git status --short` | 0 | Passed. |
| 03 | `node scripts/verify-evidence.mjs` | 1 | Failed only because the shell had `ORBITRA_MANIFEST=config/local.json` (as `.orbitra/activate.sh` sets it): 47 errors against a LOCAL manifest. Rerun with that variable unset: `PASS live=8/8, gates=8/8, reports=4/4, total=20/20`, exit 0. |
| 04 | `node scripts/web-evidence.mjs verify` | 0 | Web record signature and transaction status check passed (reads testnet). |
| 05 | `node scripts/verify-evidence-r3.mjs` | 1 | 13 errors: `evidence/r3/index.json` has no `L-R3-01` to `L-R3-13` records. |
| 06 | `node scripts/proof-matrix.mjs verify` | 1 | `RELEASE_STOP` active. Build, code, schema, contract, manifest, dependency and network digest mismatches; `QUARANTINE_SIGNING` on dependency and network. Recorded, not cleared, nothing signed. |
| 07 | `pnpm test:evidence` | 0 | Passed. |
| 08 | `pnpm --filter @orbitra/web typecheck` | 0 | Passed. |
| 09 | `pnpm --filter @orbitra/web test` | 1 | Run before a build: one suite needs `apps/web/.next/BUILD_ID`. 37 subtests passed. Passes after build (row 11). |
| 10 | `pnpm --filter @orbitra/web build` | 0 | Passed. |
| 11 | `pnpm --filter @orbitra/web test` | 0 | Passed. |
| 12 | `pnpm --filter @orbitra/web test:e2e` | 1 | Harness error, not a test result: `playwright-core` is not a repository dependency. See row 12b. |
| 12b | `ORBITRA_PLAYWRIGHT_CORE=<playwright-core 1.66.1> pnpm --filter @orbitra/web test:e2e` | 0 | 141 passed, 0 failed, 10 deferred (J01-J10 live journeys). |
| 13 | `pnpm --filter @orbitra/web test:e2e:coverage` | 1 | Same missing `playwright-core`. |
| 13b | `ORBITRA_PLAYWRIGHT_CORE=<playwright-core 1.66.1> pnpm --filter @orbitra/web test:e2e:coverage` | 1 | Real failure: `G09 360px workspace screens fit`, `/app/treasuries` scrolls sideways by 99px. |
| 14 | `cargo fmt --all -- --check` | 0 | Passed. |
| 15 | `cargo test --workspace` | 0 | Passed. Ignored tests (mostly PostgreSQL) do not run here; see row 24. |
| 16 | `cargo clippy --workspace --all-targets -- -D warnings` | 0 | Passed. |
| 17 | `bash scripts/ci-foundry.sh` | 0 | Passed. |
| 18 | `bash scripts/check-schema.sh` | 0 | Passed. |
| 19 | `bash scripts/test-classifier.sh` | 0 | Passed. |
| 20 | `bash scripts/audit-coverage.sh` | 1 | Real failure: `apps/web/src/ui/home/flow-steps.tsx:4` refers to a planning document, which the audit bans (W5). Fixed afterwards. |
| 21 | `bash scripts/scan-secrets.sh` | 0 | Passed. |
| 22 | `bash scripts/release-check.sh` | 1 | Stops on the same coverage audit violation as row 20. |
| 23 | `git diff --check` | 2 | Ran while this pass had uncommitted doc edits: it flags CRLF lines in three architecture files that were already CRLF. The base tree itself was clean (row 2). |
| 24 | `bash scripts/test-db.sh` | 0 | Passed. |
| 25 | `bash scripts/restore-check.sh` | 0 | Backup, tamper rejection, restore and checkpoint resume passed on a disposable database, 107/107 tables. |

## Release verdicts

| Subject | Verdict |
|---|---|
| No-wallet demo | Present; not re-reviewed in this pass |
| Live treasury operations | CCTP only, scripted wallet, dated 2026-12-23 and 2026-12-24 |
| Recovery | One web reclaim recorded; retry and elapsed 24 h timeout not proven |
| Directed routes | CCTP both directions recorded (inbound needed one manual step); LayerZero and Axelar only on the R2.1 set |
| Formal release | Not releasable: `RELEASE_STOP`, no R3 records, no independent review |

## Known observation

The public site answered `200` on `/`, `/judge` and `/verify` on 2026-12-24. Its build SHA was not identified.

## Register

| ID | Owner | Status | Paths | Expected result | Dependency or blocker | Next action |
|---|---|---|---|---|---|---|
| P01.1 | W3 | OPEN | `spec/route-matrix.yaml`, route docs, web route labels | One route table: 3 protocols, 4 directed routes, 2 networks; unsupported paths hidden or qualified | - | Compare UI, API and docs route lists |
| P01.2 | W1 | OPEN | money code, contracts, API validation | Atomic-unit boundary tests: zero, min, below, cap, above, overflow, precision, fee over gross | - | Map existing tests to each case |
| P01.3 | W5 | OPEN | web status and proof views | Record, simulation, assisted, scripted wallet, real extension and fresh deployment shown separately | - | Audit labels |
| P02.1 | W1 | OPEN | web policy views, `crates/api/src/{treasury,prep_r3,intents,proposer_auth}.rs`, policy contract | UI to contract trace of one policy | - | Write trace with calls |
| P02.2 | W1 | OPEN | `contracts/stellar/treasury-policy`, `tests/e01` | Allowed and refused cases for every limit | - | Map tests to cases |
| P02.3 | W1 | OPEN | approvals flow | Two distinct approvals; duplicate adds nothing; changed fields reset | Second test signer | Web rerun with assertions |
| P02.4 | W1 | OPEN | agent grants | Allowed proposal, over-budget refusal, post-revocation refusal; no self-grant or signing | - | Scripted web run |
| P02.5 | W1 | OPEN | API and web calls vs contract exports | Docs state which intent version is invoked (API uses V1; `*_v2` exports unused) | - | Verify and document |
| P03.1 | W2 | OPEN | `OrbitraVault.sol`, recovery wording | Wording matches: capacity rejection is immediately recoverable; other failures differ | - | Read contract, fix copy |
| P03.2 | W2 | OPEN | indexer, intents, timeline, recovery views | All layers agree on recovery states | - | Cross-check states |
| P03.3 | W2 | OPEN | vault tests, testnet | 86,399 and 86,400 s tested locally; real elapsed timeout recorded | Real testnet timeout needs authorisation and 24 h | Local boundary test first |
| P03.4 | W2 | OPEN | recovery observation | Balance deltas and events correlate; no double payment | - | Assert deltas on a reclaim run |
| P04.1 | W3 | OPEN | `treasury-setup.ts`, `treasuries.tsx`, `crates/api/src/rails.rs` | New treasury created and funded from web with no script | Test USDC and Sepolia gas | Reproduce from clean database |
| P04.2 | W2 | OPEN | browser flows | Success and reject-then-reclaim repeated; `VOID` prepare 503 rerun with logs | Testnet funds | Rerun |
| P04.3 | W3 | OPEN | inbound CCTP | Inbound completes with no CLI mint (2026-12-23 run needed one) | Testnet funds | Reproduce from a new burn |
| P04.4 | W3 | BLOCKED | LayerZero and Axelar rails | ORBLZ and ORBAX transfers on the current treasury | Test token holder key is not on this host; rails bound to R2.1 treasury | Obtain authorised balances |
| P05.1 | W4 | OPEN | wallet, session and auth code | Inventory of supported wallets and checks | - | Enumerate |
| P05.2 | W5 | BLOCKED | real browser extensions | Three Stellar and two EVM wallets in fresh profiles | Needs a person with real extensions; only scripted signers used so far | Human test session |
| P05.3 | W5 | OPEN | wallet error paths | Absent, locked, wrong network, rejection, account change, expiry cases | - | Extend wallet tests |
| P05.4 | W4 | OPEN | `crates/api/src/auth*.rs` | SEP-10 and SIWE binding, nonce expiry, tamper rejection, no private logs | - | Map tests |
| P06.1 | W4 | OPEN | API and indexer | Unknown submission, double click, RPC timeout, delayed finality tested | - | Map and add tests |
| P06.2 | W4 | OPEN | indexer checkpoints | Gaps and stale data visible; unknown never shown as zero | - | Inspect |
| P06.3 | W4 | OPEN | ledger | Postings match movements per asset; incomplete imports explicit | - | Reconcile a live run |
| P06.4 | W4 | OPEN | PostgreSQL backup and restore | Disposable restore with matching counts and histories | Row 25 passed; pending actions and balances not compared by this pass, no reviewer | Compare histories, pending actions, balances |
| P06.5 | W4 | OPEN | health and status endpoints | Content, network and observation age checked on all probes | - | Probe and assert |
| U01.1 | W5 | OPEN | `apps/web/app/page.tsx`, home components | Edits keep theme | - | Review |
| U01.2 | W5 | OPEN | home call to action | No-wallet demo is primary; testnet app and verify visible; duration timed | - | Time the demo |
| U01.3 | W5 | OPEN | public copy | No generic "live proof", universal approval or blanket 24h claims | - | Copy audit |
| U02.1 | W5 | OPEN | demo components | `/judge` labelled simulation from entry to reset | - | Review |
| U02.2 | W5 | OPEN | demo steps | Policy result, both approvals, failed deposit, beneficiary choice, one refusal | - | Review |
| U02.3 | W5 | OPEN | reclaimed state | Shows who got the net amount, where, claim closed; actions disabled | - | Fix copy |
| U02.4 | W5 | OPEN | `/demo` | Success and reclaim shown separately with linked transactions | - | Review |
| U02.5 | W5 | OPEN | `/verify` | Explicit real example | - | Check record |
| U02.6 | W5 | OPEN | `/verify` inputs | Known, unknown, invalid, wrong network, unavailable, tampered cases | - | Extend `verify-tx.spec.ts` |
| U03.1 | W5 | OPEN | shell and onboarding | Clear disconnected state and sign-in path | - | Review |
| U03.2 | W5 | OPEN | app navigation | Core tasks first, deep links kept | - | Review |
| U03.3 | W5 | OPEN | forms and tables | Available vs reserved, precision, destination, quote expiry clear | - | Review |
| U03.4 | W5 | OPEN | styles | No layout breaks at 320, 375, 768, 1024, 1440 px | Reproduction: row 13b, `/app/treasuries` at 360 px | Fix overflow, then sweep |
| U03.5 | W5 | OPEN | keyboard and screen reader | Keyboard, focus, labels, dialog trap, errors pass | `axe-core` not installed | Manual pass plus axe |
| A01 | W1 | OPEN | related API routes and views | Supplier verification, duplicates, CSV errors, holds, creator exclusion | Second operator | Test and record |
| A02 | W1 | OPEN | related API routes and views | Milestone quorum, disputes, grant expiry, auditor access | - | Test and record |
| A03 | W1 | OPEN | related API routes and views | Recurring duplicates, payroll, sponsorship, pools, over-limit exception | - | Test and record |
| A04 | W2 | OPEN | related API routes and views | Funding threshold, committed vs settled, partial, unmatched | Real funded receipts | Test and record |
| A05 | W1 | OPEN | related API routes and views | Proposal, queue, veto, cancel, rotate, finalized readback | Governance delay (86,400 s) | Test and record |
| A06 | W4 | OPEN | related API routes and views | Forecast gaps, staleness, valuation source; no static "oracle" | - | Test and record |
| A07 | W4 | BLOCKED | related API routes and views | Webhook claims match sender code; delivery levels separated | Public HTTPS receiver | Test and record |
| A08 | W4 | OPEN | related API routes and views | Exports: scope, precision, UTC, filters, pagination, authorisation | - | Test and record |
| D01 | W6 | OPEN | README and `docs/` | Stale references superseded, originals kept | Partly done this pass: manifest, address and evidence links, VERSIONS rows | Review PRODUCT, SETTLEMENT, ROADMAP, AGENT_DELEGATION, TREASURY_POLICIES, DEMO, demo script |
| D02 | W6 | OPEN | README | Problem, no-wallet demo, real reclaim, tools; quickstart verified by another worker | Written this pass; independent clean-clone check missing | Another worker follows the quickstart |
| D03 | W6 | OPEN | `docs/developers/`, diagrams | Method, path, scope, authorisation, idempotency, units, example, errors per route | Route inventory done ([routes](../developers/routes.md)); per-route detail and diagrams not | Document from handlers and specs |
| D04 | W5 | OPEN | `docs/assets/` | Screenshots and video match final UI | UI freeze | Recapture |
| D05 | W6 | BLOCKED | user sessions | Five consented first-use sessions | Needs real participants | Owner to arrange |
| D06 | W6 | OPEN | `evidence/` | History preserved; status checks kept separate from decoded event verification | Read; nothing edited or signed | Decoded event verification is not done for the web record |
| R1 | W6 | OPEN | section 8 baseline | Baseline rechecked | Table above | Rerun after merges |
| R2 | W6 | BLOCKED | `evidence/r3/` | `L-R3-01` to `L-R3-13` mapped and recorded | No tracked records; live runs need authorisation | Map each case |
| R3 | W6 | BLOCKED | proof matrix | Each mismatch diagnosed; signing procedure followed | `RELEASE_STOP`; signing not authorised for this worker | Resolve inputs first |
| R4 | W5 | OPEN | web specs and e2e coverage | Every test accounted for | `playwright-core` not a dependency; row 13b fails | Account for skips |
| R5 | W6 | OPEN | CI risk configuration | Critical changes keep mandatory checks | - | Review classifier |
| R6 | W6 | BLOCKED | whole candidate | Independent review, deployment drift, rollback rehearsal | Needs a reviewer other than the authors | Assign after merge |
