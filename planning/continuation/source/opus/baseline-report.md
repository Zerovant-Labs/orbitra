# Orbitra baseline audit — main @ 6f52297 (2026-12-21)

Read-only audit. `git fetch --all` was run. No files in the repo were changed.

## 0. Working tree
- Branch `main` = `origin/main` = `6f52297` ("fix(web): poll 202 broadcast finality…", PR #38).
- Only dirty item: `?? ORBITRA_COMPACT.md` (459 lines, untracked, brief dated 21 Dec 2026).
- **CI trap:** if `ORBITRA_COMPACT.md` is committed at the repo root, no C0/C1/C2 glob in `config/ci-risk.json` matches it. `scripts/classify.py` then marks it `unknown`, so `review.yml` returns `BLOCK_UNMAPPED` and `orbitra-accept` fails. Fix: commit it under `planning/` (that makes it C2 / critical-spec), or add a glob first. Adding a glob is itself a C2 change.
- Not present locally: `evidence/r3/`, the folder holding the partial R3 proofs. The proof index calls it "local untracked", so it lives on another machine or the VPS.

## 1. Remote branches and PRs
Columns: behind/ahead vs origin/main | last commit date and subject | merged?
- `origin/control/handoff` — 166/**3** | 2026-12-16 "docs: record verified Orbitra foundation publication" | **UNMERGED**.
  - Its 3 commits (0f79166, d155565, 81b691e, author "Orbitra Host A") add 13 files and 1359 lines: `evidence/lead/{G0,G1,checkouts,handoff,remote-verification}.json` and `evidence/lead/executors/E01–E08.md`.
  - `handoff.json` and `remote-verification.json` exist only on this branch. All 8 assignment prompts say to verify "baseline SHA and digest in evidence/lead/handoff.json on the authorized handoff ref", so these files are referenced and must not be lost.
  - main has since added different `evidence/lead/G0.json` and `G1.json` (from 563cc69). A merge would conflict on those two files.
  - Worth protecting as a historical H0 record. Do not delete the branch. Do not merge it blindly.
- Fully merged, ahead 0. Safe to prune with owner approval:
  - `work/e01-policy` … `work/e08-web-docs`: 154–159 behind, all from 2026-12-17.
  - `integration/v2`: 73 behind, 2026-12-19, PR #23.
  - `integration/r3`: 14 behind, 2026-12-20, cargo fmt.
  - `work/final-e02-e07`: 96 behind.
  - `work/stage4-pg-rpc`: 90 behind.
  - `fix/audit-hardening`: 74 behind.
  - `feat/ui-redesign`: 64 behind.
  - `docs/desktop-screenshot`: 62 behind.
  - `docs/remove-mobile-image`: 60 behind.
  - `docs/hackathon-submission-improvements`: 58 behind.
  - `integral-830-patch-1` and `integral-830-patch-2`: 165 behind, CI actor authorization.
- Open PRs: **none**.
- Last 10 merged PRs:
  - #38 202 broadcast finality and invite expiry
  - #37 SIWE UTF-8 and 0x signatures
  - #36 LINK_ACCOUNT challenge endpoint
  - #35 mobile mono wrap and unauth 4xx
  - #34 demo video and subtitles
  - #33 and #32 web backdrop styling
  - **#31 "Integrate R3 treasury, wallet controls, UI polish"** (the big R3 merge)
  - #30 hackathon submission docs
  - #29 removal of mobile screenshots
  - Recent authors: Dimank92 and integral-830.

## 2. Existing planning bundle (`planning/`, revision R2.1)
- 120 files. These cover the whole AGENTS.md §3 file contract:
  - product (7)
  - architecture (9 files + ADR 01–07)
  - financial (9, including `transitions.yaml`)
  - interfaces (`openapi`, `domain-types`, `contract-events`, `errors`, `database-schema`, `migrations`, `sdk`, `agent-protocol`, `compatibility`, 7 fixtures, `transition.schema.json`)
  - integrations (8)
  - security (6)
  - ux (8)
  - operations (10)
  - execution (`milestones.yaml`, `gates.yaml`, `dependency-graph`, `master-schedule`, `integration-runbook`, `change-control`, `handoff-template`, `worker-prompt-template`, `blockers`, `host-a-g0-review`, `host-a-local-release`, `assignments/E01–E08`)
  - verification (9, including `classifier-cases.yaml`)
  - submission (4)
  - root files: `traceability.yaml`, `assumptions-and-blockers.md`, `validation.md`, `schemas/records.schema.json`, `validate.py`, `SHA256SUMS`
- `planning/SHA256SUMS`: 121 entries, including root `AGENTS.md`. Running `shasum -c` from the repo root passes. **The bundle is unmodified since commit 4050009 (2026-12-16).** Planning history has only 2 commits.
- **PLAN-STATUS.md (16 Dec IST):**
  - "Technical G0 remains blocked." The founder authorized H0 and a conditional local fixture executor release.
  - The repo is public. GitHub branch protections are available but not configured.
  - Release scope requires actual test USDC, ORBLZ and ORBAX transfers. Readiness target is Dec 28 (IST).
  - The founder's G0 decision is reserved until B01–B04 close.
- **Blockers (`assumptions-and-blockers.md`):**
  - B01 Circle: match WASM/bytecode to pinned source; specify the allowance and burn auth tree.
  - B02 LayerZero: DVN/executor readiness, OFT build provenance, XLM fee payer and refund.
  - B03 Axelar: registry WASM hash ≠ deployed hash; manager/Hub registration; fee and refund.
  - B04 L0: lockfile rehearsal, Rust and LGPL license notices, wallet connector validation.
  - B05 organizer rules: **waived** by the founder.
  - B06 Host A: signed remote-mutation authorization and branch rules.
  - B07 operator: deployment accounts, budgets, DNS, per-batch approval.
  - B08 database: SQLx migration, concurrency and RLS rehearsal.
  - All are written as of 16 Dec. None is updated with the later live results (L01–L08 on 18 Dec).
- **`milestones.yaml`:**
  - `revision: R2.1`, 58 tasks, E01-A-1 … E08-D-1.
  - Fields per task: `id`, `milestone`, `worker`, `task`, `start`, `acceptAlso`, `hoursActive`, `reviewHours`, `h`, `es`/`ef`/`ls`/`slack`, `allowed` (exact paths), `inputs`, `outputs`, `acceptance`, `tests`, `gate`, `evidence`, `pr` (target `integration/v2`), `status`.
  - **All 58 tasks say `status: NOT_STARTED`**, even though the code is implemented and merged. The ledger is stale.
- **`gates.yaml`:**
  - G0–G8, each with `target`, `signer`, `conditions`, `record` (`evidence/lead/Gn.json`) and `requiredFields` (sha, specDigest, observedAt, result, evidenceHashes, signer, approvalRef).
  - `state`: G0 `BLOCKED`, G1+ `NOT_STARTED`.
  - **Contradiction:** `evidence/lead/G0.json` through `G7.json` on main all say `result: PASSED`, commit `563cc69`, 2026-12-18. G0, G1 and G6 are level LOCAL; the others are TESTNET.
  - These records have no founder `approvalRef` in the gates.yaml sense. They are self-recorded by the implementation run.
- **Assignments E01–E08** (116–207 lines each):
  - Each one is headed "NOT RELEASED".
  - Each has a start prompt bound to `work/e0N-*`, R2.1, and `evidence/lead/handoff.json` on the handoff ref, plus clone/verify bash.
  - Domains:
    - E01 policy
    - E02 settlement
    - E03 CCTP
    - E04 LayerZero
    - E05 Axelar
    - E06 backend (DB, API, indexer)
    - E07 agent and SDK
    - E08 web and docs
- **`schemas/records.schema.json`:** a JSON Schema 2020-12 for every planning YAML/JSON record, keyed by relative path (for example `architecture/dependency-versions.yaml`, `ownership.yaml`).
- **`validate.py`:**
  - Offline structural checker: inventory, schema shapes, referential integrity, DAG acyclicity via networkx, OpenAPI validation, SHA256SUMS. It "never authorizes a gate".
  - Needs `networkx`, `pyyaml`, `jsonschema` and `openapi_spec_validator`. It **fails here** with `ModuleNotFoundError: openapi_spec_validator`. Use the `scripts/requirements.txt` venv, as the `critical-spec` CI suite does.
- **ORBITRA_COMPACT §8 deliverables, mapped to existing equivalents:**
  - `START_HERE.md` → partly `planning/README.md` and `operations/host-bootstrap.md`. **No equivalent.**
  - `baseline.md` → **absent**. This audit is the seed.
  - `sources.md` → `integrations/sources.md`. Needs a delta since R2.1, plus licenses and the 10 S-sources and A0–A9.
  - `features.yaml` (131 IDs) → `product/requirements.yaml` only has **40 ORB-REQ IDs**. The 131 compact IDs are not tracked: SET 18, GOV 20, RISK 18, AGT 14, B2B 16, EVD 13, LIQ 12, REL 20. **Absent.**
  - `product/journeys.md` (J01–J10) → `product/personas-and-journeys.md` uses personas P01–P06, not J01–J10. **Partial.**
  - `product/permissions.yaml` → `security/authorization-matrix.yaml`. The compact role set differs (owner, admin, maker, approver, guardian, operator, beneficiary, delegate, auditor, public viewer). **Partial.**
  - `ux/sitemap.md` → `ux/sitemap.yaml`
  - `ux/design-system.md` → same file
  - `ux/screens/` → `ux/page-specifications.md` and `screen-state-matrix.yaml`. **Partial.**
  - `ux/interaction-matrix.yaml` → `component-inventory.yaml` and `screen-state-matrix` cover part of it. **Absent** as specified.
  - `architecture/` → exists
  - `decisions/` → `architecture/adr/01–07` and `decisions-index.md`
  - `verification/claims.yaml` → `product/claims-matrix.yaml`. It needs the compact evidence classes: historical, partial, current-verified, and so on.
  - `verification/scenarios/` → `golden-scenarios.md`, `live-testnet-plan.md` and `test-matrix.yaml`. **Partial.**
  - `operations/` → exists (10 files)
  - `execution/graph.yaml` → `milestones.yaml` and `dependency-graph.md`
  - `execution/ownership.yaml` → `architecture/ownership.yaml`
  - `execution/tasks/<id>.md` → **absent**. Today there are only worker-level assignments.
  - `execution/control/` (`backlog`, `leases`, `events.jsonl`, `blockers`, `decisions`, `integration`, `status`) → **absent**. `execution/blockers.md` and `change-control.md` cover part of it.
  - `execution/prompts/` (L0, 4 configurations, reviewer, successor) → **absent**. Today there are only E0N start prompts and `worker-prompt-template.md`.
  - `PLAN_REVIEW.md` → `validation.md` and `PLAN-STATUS.md`. **Partial.**
- **Legacy assumptions that conflict with the compact** are listed in §7.

## 3. Proof state
- **Manifest** (`config/testnet.manifest.json`):
  - mode `TESTNET`, revision `R2.1`
  - `epoch` is a **placeholder** `0x1111…1111`
  - `specDigest` `e031886a…cd691` (the sha256 of `spec/SHA256SUMS`)
  - configDigest `a9c250ca…441c`
  - `routesEnabled` lists all 4 routes
  - Also present: `config/testnet.r3.manifest.example.json` (example only) and `evidence/lead/deployment.json` (PASSED, commit 563cc69).
- **Public URL drift:** G7 and deployment.json record `https://orbitra.79-137-204-191.nip.io`. The R3 docs use `https://orbitra.zerovant-labs.tech`.
- **Deployed R2.1 contracts:**
  - Stellar testnet: TreasuryPolicy `CBLCHD…URGE4AZ`, RailCctp `CBZVAT…`, RailLayerzero `CAERXR…`, RailAxelar `CBLEAR…`, ORBLZ SAC `CBLUMD…`, ORBAX ITS `CAI6IJ…`.
  - Sepolia: OrbitraVault `0x1324eE36…7Da7BA`, ReferenceDeposit `0x2A4951de…`, OrbitraTestOFT `0x48b4f43a…`, ORBAX InterchainToken `0xd1b63122…`.
  - Per the proof index, live contracts **run pre-R3 bytecode**. R3 `UsedDigest` replay hardening exists in source only and is not deployed.
- **`docs/SUPPORTED_ROUTES.md`:**
  - 4 routes:
    - `cctp-stellar-sepolia-usdc-v1`: TRANSFER_AND_ACTION, Vault + ReferenceDeposit, recovery
    - `cctp-sepolia-stellar-usdc-v1`: assisted funding, no policy
    - `oft-stellar-sepolia-orblz-v1`
    - `its-stellar-sepolia-orbax-v1`
  - All are labeled `LIVE_VERIFIED`, but on historical R2.1 evidence.
  - It admits `spec/route-matrix.yaml` still says DOC_VERIFIED/UNVERIFIED with `enabled:false`, and calls the manifest the runtime truth. This is a known inconsistency.
- **Historical R2.1 cases (L01–L08):** all observed 2026-12-18T17:00:30Z, `PASSED`, bound to commit `563cc6946172…` (PR #20, an ancestor of main, 79 commits back) and specDigest e031886.
  - L01 — Soroban governance `pin_wasm`/`upgrade` and `set_rails`. Txs: Stellar `f3cd5955…`, `e78ed10b…`. Note: single test admin key.
  - L02 — CCTP Sepolia→Stellar, standard and fast. Txs: burn `0x199608…` → `mint_and_forward` `3667e3b2…`; fast burn `0x880219…` → mint `4f3db684…`. Note: TRANSFER only.
  - L03 — CCTP Stellar→Sepolia, 1.0 USDC, COMPLETED. Txs: dispatch `fb38c032…` → `receiveCctp` `0x700cce…` → `execute` `0x91659b…` → `withdraw` `0x32b568…`.
  - L04 — CCTP outbound, 2.0 USDC, RECLAIMED. Txs: dispatch `dc643296…` → `receiveCctp` `0xabd36f…` → `execute` rejected `0x96386b…` → `reclaim` `0x11397b…`.
  - L05 — adversarial checks. Txs: duplicate `receiveCctp` `0x65dab2…` (status 0) and non-endpoint `lzReceive` `0xe587f5…` (status 0). Soroban denials (#6 Amount, #7 Budget, #8 Approval) were `--send=no` simulations at ledger 6317915, not paid txs.
  - L06 — LayerZero OFT, 0.1 ORBLZ. Txs: dispatch `8b1691b3…` → `lzReceive` `0x44782e…`. Note: 1000000 atomic in, 100000 minted.
  - L07 — Axelar ITS, 1.0 ORBAX, two-hop Hub. Txs: dispatch `a1210f8e…` → Sepolia mint `0xbaced0…`.
  - L08 — PG17, indexer, SDK parity. References L03 and L04. Results: 34 RLS tables, restart verified, SDK parity.
- **Fresh R3 cases (L-R3-01..13):** overall status `PENDING`. The definitions are in `docs/hackathon/TOMORROW_LIVE_TEST_SHEET.md`.
  - L-R3-01 — SEP-10 register, invite, cross-org 403/404, stale scopeEpoch. **PARTIAL:** org `b3e2593b…` registered (HTTP 201) on 2026-12-20; the rest is pending. Evidence file `evidence/r3/L-R3-01.json`, not in this checkout.
  - L-R3-02 — isolated TreasuryPolicy deploy plus funding. **PARTIAL:** `CreateContractV2` tx `946e0b47…` → `CDSJ2VM6…DUG2A`; funding tx pending (2026-12-20).
  - L-R3-03 — browser activate, simulate, approve, reserve, dispatch, pause and delegate. Pending.
  - L-R3-04 — CCTP Stellar→Sepolia dust probe and attestation. Pending.
  - L-R3-05 — CCTP Sepolia→Stellar dust probe. Pending.
  - L-R3-06 — LayerZero ORBLZ with real `lz_guid`. Pending.
  - L-R3-07 — Axelar ORBAX with `its_token_id` and message ID. Pending.
  - L-R3-08 — failed destination action plus ≥86400 s vault timelock retry/reclaim and an early-reclaim revert. **PARTIAL:** 2.0 USDC burn `79380e93…` and Iris attestation `0xd3026f47…` done; `receiveCctp` and timelock reclaim pending (2026-12-20).
  - L-R3-09 — 3 Stellar and 2 EVM wallet live txs, XDR tamper, replay. Pending; only wallet discovery is shown.
  - L-R3-10 — controlled SUBMISSION_UNKNOWN reconciliation with no duplicate tx. Pending.
  - L-R3-11 — bounded agent grant, over-cap, stale and revoked rejects. Pending.
  - L-R3-12 — restart with gap 0, PG backup/restore, SDK parity, exports. Pending.
  - L-R3-13 — clean-profile desktop and mobile walkthrough. Pending.
- **No R3 case is bound to a revision.** The partial R3 runs record no commit SHA in the docs, and their JSON is not in Git. Verification scripts: `scripts/verify-evidence.mjs` (R2.1) and `scripts/verify-evidence-r3.mjs`.

## 4. `spec/`
- Files: `compatibility.md`, `contract-events.yaml`, `domain-types.yaml` (`revision: R2.1`), `errors.yaml`, `openapi.yaml` (`info.version 1.0.0`), `route-matrix.yaml`, `transitions.yaml`, `event-schemas/transition.schema.json`, `fixtures/{denial,http,pending,reconciliation,recoverable,success,unknown}.json`.
- `spec/SHA256SUMS`: 15 entries, all OK. The digest of the file itself is `e031886a57b05f289cb1cb14c5596d9c3ff36b16d4f267c2b48fc416806cd691`, matching the manifest and the L-records.
- The spec files are unchanged since 4050009. Commit 35839dd (2026-12-18) only added SHA256SUMS.
- The spec files are byte-identical to `planning/interfaces/*` and `planning/financial/transitions.yaml`, except `route-matrix.yaml`, which differs from `planning/integrations/route-matrix.yaml`.
- **OpenAPI drift:**
  - Code has about 55 `/api/v1` paths; the spec has 44.
  - R3 endpoints exist in `crates/api` but are **not in the frozen spec**:
    - `auth/register/{challenge,verify}`
    - `auth/invitations/{challenge,accept}`
    - `auth/select-organization`
    - `organizations/{id}/{invitations,members}`
    - `preparations` with `{id}/broadcast`
    - `treasuries/{id}/accounts/challenge`
    - `treasuries/{id}/funding/prepare`
  - Migrations 0003–0007 (r3_auth, preparations, observations, durable_actions, treasury_roles) also go beyond R2.1 `database-schema.md`. The spec digest was not bumped for R3.
- **`transitions.yaml` states vs code:** 36 transitions across 8 machines.
  - The machines are policy, proposal, reservation, source, delivery, receipt, action and recovery.
  - Spot-check: names match `crates/settlement/src/lib.rs` (ProposalState, DeliveryState, ReceiptState, ActionState) and `crates/rail-common/src/wire.rs` (PolicyState, ReservationState, ClaimState = recovery, AttemptState = source). Examples: `SUBMISSION_UNKNOWN`, `FAILED_SOURCE`, `RETRY_PENDING`, `ABANDONED`, `RECLAIMED`, `SPENT`. No mismatch found.
  - `crates/domain` has only error enums (MoneyError, IntentError, StrKeyKind).
  - The Soroban `ContractError` covers Auth, Version, Paused, Expired, Route, Amount, Budget, Approval, Replay, and more.
  - **Missing vs compact §6:** there are no `obligation` or `leg` machines and no supplier/B2B or multi-recipient model.

## 5. CI
- **`.github/workflows/review.yml` ("Review"):**
  - Trigger: `pull_request` types opened, reopened, ready_for_review, synchronize, edited, converted_to_draft. There is no push trigger.
  - Concurrency is set per PR and head SHA, with no cancellation.
  - Job `orbitra-classify`:
    - Checks out the **base SHA**, so the classifier and policy come from a trusted base.
    - Verifies the PR head and merge refs.
    - Runs `scripts/classify.py --base --head --merge`.
    - Decisions: `BLOCK_UNMAPPED` (any unknown path), `NOT_REQUIRED` (non-draft, risk not C2), `RUN` (non-draft C2), `WAIT_REVIEW` (draft).
  - Job `${{ matrix.suite }}` (verify): runs `scripts/ci-suite.sh <suite>` only when the decision is `RUN`.
  - Job `orbitra-accept` (`if: always()`): passes only on `NOT_REQUIRED:skipped` or `RUN:success`. Otherwise it fails, so draft PRs fail too.
- **`.github/workflows/gates.yml` ("Critical gate verification"):**
  - Trigger: `workflow_dispatch` only, with inputs `candidate` SHA (40 hex), `gate` G1–G8 and `suites`.
  - Job `critical-batch` runs only when the ref is main and the actor is `integral-830` or `Dimank92`.
  - G6 forces all 11 suites.
- **`scripts/classify.py` and `config/ci-risk.json`:**
  - It classifies the full merge-base diff, with renames counting both sides.
  - Rule order:
    1. C0 globs: `docs/editorial/**`, `apps/web/public/art/**`, `apps/web/app/theme.css`.
    2. C1 globs: `apps/web/src/presentation/**`, `examples/read-only/**`.
    3. Everything else must match C2, or it is unknown.
  - C2 is very broad. It includes all of `apps/web/**`, `docs/**`, `planning/**`, `README.md`, every manifest and lockfile, and every worker path. **In practice almost every PR is C2.**
  - Suite mapping:
    - CI files (`.github/**`, `scripts/classify.py`, `test-classifier.sh`, `tests/lead/**`, `config/ci-risk.json`) → `critical-ci`.
    - `spec/**`, `planning/**`, `packages/generated-types/**` → `critical-spec`. `spec/**` and generated types also trigger all 8 worker suites.
    - `crates/rail-common/` → all suites.
    - Shared files → `critical-release`. Root toolchain and lockfiles also trigger all suites.
    - Owner paths → the owner's suite plus `impacted`. E01 impacts all others. E02–E05 impact backend. E07 impacts backend and web.
  - Suites (11): `critical-{policy,settlement,cctp,layerzero,axelar,backend,agent-sdk,web-docs,spec,ci,release}`. They run via `scripts/verify-worker.sh`, `check-schema.sh`, `test-classifier.sh` and `provenance.sh`. Foundry is used for settlement and layerzero.

## 6. Toolchain pins
- Rust: `rust-toolchain.toml` channel `1.100.1`, minimal profile, rustfmt and clippy, target `wasm32v1-none`.
- Node `22.22.0` (`engines`); `packageManager: pnpm@10.32.1`. There is no `.nvmrc`.
- Foundry: `scripts/install-contract-tools.sh` pins forge `1.5.1` (sha256 per platform, linux_amd64 and darwin_arm64) and solc `0.8.30`. `foundry.toml`: src `contracts/external`, evm `cancun`, 200 optimizer runs.
- stellar-cli: **not installed by `install-contract-tools.sh`**. It is pinned only in `planning/architecture/dependency-versions.yaml` as `30.0.1`, with status CANDIDATE.
- Cargo workspace members (15):
  - crates: domain, settlement, rail-common, rail-cctp, rail-layerzero, rail-axelar, api, indexer, agent, sdk
  - contracts/stellar: treasury-policy, rail-cctp, rail-layerzero, rail-axelar
  - examples/rust
  - There is no `contracts/stellar/settlement-vault`. The vault is EVM: `contracts/external/settlement/OrbitraVault.sol` and `ReferenceDeposit.sol`, plus `contracts/external/rail-layerzero/OrbitraTestOFT.sol`.
- `soroban-sdk = "=25.3.0"` (workspace).
- Web: next `16.5.1`, react `19.2.4`, `@stellar/stellar-sdk 17.5.0`, `@creit.tech/stellar-wallets-kit 2.8.0`.
- `compose.yaml`: `postgres:17.12-bookworm@sha256:1eff563f…` and `caddy:2.8.4-alpine`.
- Migrations: `0001_foundation` … `0007_r3_treasury_roles`.

## 7. Root AGENTS.md (R2) vs ORBITRA_COMPACT contradictions
1. **Baseline:**
   - AGENTS says "Greenfield; no existing code assumed eligible".
   - Reality: a shipped R2.1 and R3 codebase, deployed testnet contracts, and a live VPS.
   - The compact requires protecting existing work and recording an amendment.
2. **Staffing:**
   - AGENTS requires exactly 8 executors E01–E08 plus L0.
   - The compact has 3–5 sessions (Codex and Claude mixes), with E01–E08 as queued responsibilities. Peer review rotates, there is no self-acceptance, and the same operator's accounts do not count as independent.
3. **Schedule:**
   - AGENTS sets a 120 h plan from H0 plus 48 h contingency, with gates at H8–H120.
   - The compact separates person-effort from elapsed time, uses waves P0/H0/W1–W3 and F/I packets, and names no fixed hours. PLAN-STATUS targets Dec 28 IST.
4. **Deliverable tree:**
   - AGENTS §3 defines the `planning/` contract.
   - The compact §8 wants `planning/continuation/` (or mapped equivalents) with START_HERE, baseline, features.yaml, journeys, permissions, interaction-matrix, execution/tasks, control, prompts and PLAN_REVIEW. These need a path map plus an ADR, because AGENTS allows consolidation only by ADR.
5. **Requirements:**
   - AGENTS uses the ORB-REQ registry (40 in the repo).
   - The compact has 131 feature IDs in 8 families, plus 10 S-sources and J01–J10. None of these are tracked yet.
6. **Actors:**
   - AGENTS has personas P01–P06.
   - The compact has 10 object-level roles, including guardian, maker, beneficiary and public viewer, with duty separation and invite/session rules.
7. **Route scope:**
   - AGENTS wants LayerZero and Axelar to be full design and implementation targets with live verification, and allows "TRANSFER_AND_ACTION".
   - The compact freezes LayerZero ORBLZ and Axelar ORBAX as Stellar→Sepolia **transfer only**: no USDC, reverse, action or reclaim. CCTP inbound is assisted funding only.
   - The compact adds the S2 inbound gate: `mintRecipient` and `destinationCaller` set to CctpForwarder, with per-mint attribution.
8. **Product focus:**
   - The compact puts supplier/obligation journeys first ("bridge success can leave obligation open"), then governed multi-recipient payments (up to 5 legs), B2B, LIQ and privacy (EVD-08–13).
   - None of this is in AGENTS or the current spec/state machines.
9. **State model:** the compact requires obligation and leg machines, mixed-state precedence including disputed, and journal before/after. The spec has 8 machines without these.
10. **Control plane:**
    - AGENTS uses `integration/v2` and `work/e0N-*` branches, per-worker status files, and G0–G8 gates.
    - The compact proposes a `control/orbitra-next` ref, per-task generation branches `work/F02/g1`, leases with 15/45 min heartbeat and expiry, `events.jsonl`, and coordinator epochs.
    - The existing `control/handoff` ref is unmerged legacy.
11. **Gate semantics:**
    - Under AGENTS, G0 needs a founder signature.
    - The repo holds self-recorded `G0–G7 PASSED` JSONs at 563cc69, while `gates.yaml` says G0 is BLOCKED and milestones are all NOT_STARTED.
    - The compact requires separating planned, implemented, integrated and proven status.
12. **New compact obligations not in AGENTS:**
    - Post-G7 operator trials: 5 walkthroughs, ≥4 correct, 0 false completions.
    - Clean-room offline verifier.
    - A versioned receipt schema with redaction.
    - Retaining legacy `ORBITRA/INTENT/1` decoding.
    - DB compatibility windows and flags.
    - Rehearsal of chat-free replacement.
13. **Lean CI:** the two documents agree on lean CI. AGENTS §11 is consistent with the compact §7.

## 8. ORBITRA_COMPACT.md
- The file is untracked. It is unmapped by the CI classifier: committing it at the root gives `BLOCK_UNMAPPED`. It cites source snapshot `6f522971`, which equals the current HEAD.
