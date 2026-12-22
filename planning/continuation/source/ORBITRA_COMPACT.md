# Orbitra • Zerovant Labs • 21 Dec 2026

**L0 planning only.** Plan a usable Stellar treasury for policy-controlled cross-chain payments, verifiable settlement and beneficiary recovery. Finance must know who approved, where funds sit, what remains owed and the next safe action. A successor must resume from Git alone.

## 1. Mandate and reading order

- L0 reads this once in full. Persist decisions and cite IDs instead of copying context. On resume read control changes, current instructions, packet, dependencies, last checkpoint and affected sections. Workers need sections 1–2, assigned section 4 rows, matching section 3 sources, relevant sections 5–7, sections 9–10 and applicable gates. Fetch linked details for ambiguities. Never omit safety rules. Load by heading or ID. Route each prompt to its packet, refs and changed evidence. Report deltas only. Keep full records in Git.
- Inspect latest authorized branch, full SHA, dirty tree, active PRs, tools, plans and release evidence. Protect ongoing work. Reconcile root/nested `AGENTS.md`, `planning/README.md`, `planning/PLAN-STATUS.md`, `planning/execution/`, `planning/product/`, `planning/ux/`, `spec/`, `config/` and code. Record amendment and required approval for legacy greenfield/eight-executor assumptions. Schedule E01–E08 as responsibilities across 3–5 sessions. Preserve historical decisions.
- Produce local section 8 artifacts and run section 11 checks. No implementation until owner release. No signing, deployments, publication, fund movement, rule changes or pushes without explicit authorization. Resolve routine choices from official docs. Escalate authority, risk acceptance, money, access and material scope decisions only. Log owner, affected IDs, safe behavior, next experiment and exit test. Continue unaffected work.
- Prove one complete supplier journey through failure and recovery first, then governed multi-recipient payments. Bridge success can leave the obligation open. Enforce this in UI, accounting, API and receipts before route, recommendation or visual expansion.

## 2. Baseline and hard boundaries

Read links A0–A8 in appendix. Source review at 6f522971 certifies no deployment, result or availability. Recheck at planning SHA. Documented testnets only.

- Stellar → Sepolia. Circle CCTP V2 USDC under Soroban policy, destination vault `REFERENCE_DEPOSIT`. Beneficiary-only recovery when eligible. Burn ≠ delivery. Reference action ≠ yield deposit. Reclaim never reverses burn.
- Sepolia → Stellar. CCTP V2 USDC assisted funding. EVM wallet signs, separate single-use approval, no source treasury counter, outbound policy or outbound recovery.
- Stellar → Sepolia. Policy-controlled LayerZero OFT test ORBLZ and Axelar ITS test ORBAX transfers only. No USDC, reverse, action or reclaim.
- Compare route docs, deployment manifest and proof index. L01–L08 historical R2.1, L-R3-01 through L-R3-13 pending at snapshot. Keep partial evidence separate. Manifest flags alone cannot prove fresh execution.
- Trace `crates/domain/src/intent.rs` and `contracts/stellar/treasury-policy/src/lib.rs` and sibling `dispatch.rs`. Distinguish payment approval, admin powers and actual address control. Reconcile cumulative spend, reservations and outstanding liabilities before new limits. Preserve `ORBITRA/INTENT/1` verification.
- Trace `contracts/external/settlement/OrbitraVault.sol`, `crates/settlement/src/`, `crates/api/src/intents.rs`, `crates/indexer/`, `crates/agent/`, both SDKs and `apps/web/app/`. Preserve immutable vault claims and deployment rules. Assess separate action deployment/version. No unreviewed migration, sweep or lost recovery.
- For every assumption log official doc URL, version, date, network and test. Verify pinned SDKs and deployment registries. Recheck before coding.

## 3. Source patterns → Orbitra decisions → decisive tests

Prior review order. S links in appendix pin code. Inspect tests, dependencies and licenses before reuse. No safety/live inference. Adaptations are proposals.

1. **S1 titian** checks distinct attestors, provider config, context, payee, amount, currency, time and consumes stable payment ID. Bind supplier and obligation to versioned milestone evidence with disputes. Reject same payment across provider versions. B2B-09, EVD-04–07.
2. **S2 ClearRail** landing hook, direct or bounded split payout, vault, measured mint, replay guard, capped relay fees, fallback credit. Sign up to five legs with isolated liabilities/recovery. Two settle, retry third once, prove balances and no duplicate. SET-01–15.
3. **S3 Astro-la-Vista** restricts emergency operation and protected wallet. Guardian stops new risk but cannot approve or redirect existing claims. GOV-04–07, AGT-12.
4. **S4 AegisFi** price bands, time, history and parity tests. Stale data blocks dependent spend only, preserves recovery. Show age, trigger, consequence and identical preview/contract reasons. RISK-07–08, REL-07.
5. **S5 SteBriTra** signed machine orders, sequence, limits, supplier acceptance, escrow roles. Review ERP purchase orders binding every financial term. Reject changed supplier address, amount or replayed sequence. B2B-06–09, AGT-13.
6. **S6 prova** compares versions on same fork. Rehearse real history, gate upgrades on reviewed artifacts. Changed authorization blocks release, uncovered cases stay unknown. GOV-20, REL-08–09.
7. **S7 VeilCash** recipient, proof, allowed root and single-use nullifier. Minimize receipts, scope disclosure, separately review private payroll. Reject duplicate claims, substituted recipients and new private exports after revocation. EVD-08–10, EVD-12–13.
8. **S8 plasticity** learns delayed trade outcomes. Advise from finalized cost, latency and recovery. Pending ≠ success. Abstain on sparse/incompatible samples. LIQ-09–12.
9. **S9 standby** weighted contributions bounded by balance, allowance and caps. Explicit mandates, exact refunds. Revocation cannot silently exceed others’ mandates. LIQ-01–05.
10. **S10 SoroBox** separates expected contract rejection from infrastructure failure. Settlement Lab role switching, replay, negative controls and bundles. RPC outage during denial test means evidence unavailable. REL-01–05, REL-18–20.

Inspect supplementary math, parity, gate and evidence tests in appendix. Record transfer, rejection, local constraint and verifier per source.

**S2 inbound gate.** On documented Stellar CCTP set both `mintRecipient` and `destinationCaller` to official `CctpForwarder`. Encode ultimate typed Stellar recipient in documented hook. Independently attribute each mint to exactly one approved plan without trusting relayer claims. Compare isolated receiver and verified event attribution. Prove replay, unsolicited deposits, trustlines, reserves, fees and eligibility. Separate forwarding from follow-up actions unless proven otherwise. If attribution fails, block new route and retain assisted funding.

## 4. Feature register

131 unique IDs. Each line gives ID, stage, source and mandatory outcome/test. S1–S10 inspire 89 rows. O covers 42 Orbitra-specific requirements. Counts track scope only.

- A (46) prove and harden supported testnet core, including audits, repairs, UX and receipts.
- B (59) governed suppliers, splits and enterprise controls. Prove primitives before enabling customer flows.
- C (19) expansion gated by capabilities and operations. Specify design, prerequisites, owner and success test.
- R (7) falsifiable research with go/no-go decision. No support claims before approval, implementation and verification.

Retain stricter gates. For every row including deferrals, classify at current SHA against code, tests, browser path, deployment and proof. Use verified for revision, implemented unverified, partial, missing, blocked or research. Cite path and line or immutable evidence per positive claim. Preserve working paths and regression tests. Decompose into bounded tasks covering every gap, dependency and verification.

Keep administration, supplier operations and evidence together. Exclude public P2P arbitration, autonomous trading, consumer lending, generic hardware management, anonymous cash transfers and empty future navigation.

### 4.1 Settlement and destination actions

- SET-01 B S2 Govern inbound USDC after attribution. Quarantine unattributed funds.
- SET-02 B S2 Commit ordered actions. Any leg/fee edit voids approval.
- SET-03 B S2 Preview 1–5 validated recipients and total. Reject excess.
- SET-04 B S2 Define fixed, basis-point and mixed allocation order and insufficient net.
- SET-05 B S2 Derive stable leg IDs from plan and position. Reordering changes plan.
- SET-06 B S2 Recover eligible legs independently. Never reexecute closed legs.
- SET-07 A O Isolate liabilities by org, treasury, asset, intent and applicable leg. Prove no cross-funding.
- SET-08 A S2 Pre-sign action simulation shows quote age, destination effects and unavailable checks.
- SET-09 A S2 Separate provider/relayer fees. Checked integer math enforces signed gross and fee caps.
- SET-10 B S2 Add bounded sponsorship. Explain payer, reserves, failures and self-pay fallback.
- SET-11 B S2 Register adapter identities, versions and operations. Removal blocks new use.
- SET-12 C S2 Integrate one reviewed external deposit protocol. Prove beneficiary credit by balance delta.
- SET-13 B S2 Enforce minimum received or shares. Reject short pulls, wrong beneficiary and residual allowances.
- SET-14 B O Amend only before irreversible execution. Invalidate old plan and reapprove.
- SET-15 A S2 Reject unrepresentable 7→6 decimal dust. Show deterministic split remainders.
- SET-16 A O Expose directional capabilities, actions, recovery, evidence age and health. API rejects unsupported calls.
- SET-17 C O New USDC corridor needs official support, verified deployment, failure drills and fresh receipts.
- SET-18 R O Research OFT and ITS recovery separately. Hide controls until each proven.

### 4.2 Governance and policy

- GOV-01 B O Independent critical admin quorum distinct from payment approval.
- GOV-02 B O Delay loosening. Show pending diff, activation time, cancellation and veto rights.
- GOV-03 B S3 Tighten promptly after approval. Revalidate pending work, preserve funded claims.
- GOV-04 A S3 Narrow guardian. Test forbidden payment, redirection and unpause.
- GOV-05 A S3 Pause new risk on one route, keep another usable.
- GOV-06 B S3 Pause asset across routes. Prove others unaffected.
- GOV-07 B S3 Disable faulty adapter, preserve safe withdrawal or authorized recovery.
- GOV-08 B O Rotate signers preserving quorum and auditable effective versions. Revoke removed keys.
- GOV-09 A O Reject stale approvals on policy, authority, route, recipient or quote-bound change.
- GOV-10 B O Define organization, treasury and role inheritance. Negative-test tenant/object boundaries.
- GOV-11 B O Enforce department allocations under treasury ceiling. Show both remaining balances.
- GOV-12 B O Rolling 24h spend includes reservations. Test exact edge.
- GOV-13 C O Weekly/monthly limits specify timezone, reset and overlap.
- GOV-14 B S5 Aggregate beneficiary exposure across aliases and split payments.
- GOV-15 B O Share delegate parent cap. Concurrent requests cannot exceed it.
- GOV-16 B O Quorum by amount/risk. Test boundaries and cumulative split evasion.
- GOV-17 B S5 Reserve, partially capture, release and expire holds. Reconcile uncaptured amount once.
- GOV-18 B O Two independent approvals per exact expiring single-use exception. Preserve hard bans.
- GOV-19 C S4 Multi-asset issuer identity, units, valuation freshness and exposure conversion.
- GOV-20 B S6 Bind upgrade to reviewed artifact, config and rehearsal. Service old liabilities.

### 4.3 Risk and decision quality

- RISK-01 A O Show reserved, in-flight, unresolved, settled and recovered separately. Count each exposure once.
- RISK-02 B O Cap outstanding per route. Unresolved dispatch retains consumption.
- RISK-03 B O Aggregate network exposure across providers without duplication.
- RISK-04 B O Provider ceiling across routes. Show exact limiting constraint.
- RISK-05 B S5 Bound supplier/counterparty exposure across outstanding invoices.
- RISK-06 C S4 Define concentration denominator. Handle missing valuations and zero total.
- RISK-07 B S4 Set oracle age, source minimum and disagreement tolerance. Block dependent decisions if unknown.
- RISK-08 B S4 Detect stablecoin deviation. Record response and test false-alarm recovery.
- RISK-09 A O Check authorization, trustline, freeze and clawback flags. Distinguish freeze capability from active freeze.
- RISK-10 A S6 Verify chain, contract, executable version and critical dependencies. Escalate mismatch.
- RISK-11 A O Decode exact signing payload. Match approved recipient, asset, amount, fee, action and network.
- RISK-12 A S4 Every hold/block returns rule ID, observation, threshold, evidence age and permitted next step.
- RISK-13 B S1 Check external signed verdict scope, issuer, expiry and replay. Never override policy.
- RISK-14 A S8 Show route health from recent probes, finality lag and incidents. Stale means unknown.
- RISK-15 B S3 Define breaker trip/reset, hysteresis, cooldown and audited manual override.
- RISK-16 A S3 Assign aged/ambiguous cases to operator. Timestamp investigation record.
- RISK-17 C S4 Stress delayed funds, fee spikes and simultaneous claims. Report liquid shortfalls.
- RISK-18 A S4 Version inputs and rules. Reproduce approval reasons after config changes.

### 4.4 Treasury automation

Treasury agents differ from development sessions. Separate permissions and records.

- AGT-01 A S5 Unique actor scoped to treasury/action types. Default proposal-only.
- AGT-02 B S5 Show and enforce per-agent rolling spend and remaining allowance before submit.
- AGT-03 B S5 Restrict merchants, assets, networks and actions. Reject unlisted recipient variant.
- AGT-04 A S5 Expire/revoke capabilities. Recheck open proposals at execution.
- AGT-05 B O Bind one purchase to digest, cost ceiling and expiry. Reject reuse.
- AGT-06 B S1 Bind allow/hold/block to actor and intent. Reject forged/mismatched responses.
- AGT-07 A O Same policy, simulation and human review as manual proposals.
- AGT-08 B O Shared department budget across human and automated spending.
- AGT-09 A O Race two requests for last allowance. Only one reservation succeeds.
- AGT-10 R O Isolated x402 sandbox with domain, price, replay and cumulative spend limits.
- AGT-11 C O Scoped MCP read/proposal tools. Prevent prompt-driven escalation and secret leakage.
- AGT-12 B S3 Preauthorized defense only. No arbitrary transfers, redirects or self-grants.
- AGT-13 B S5 Authenticate machine sequence, epoch and full order terms. Deduplicate delivery.
- AGT-14 A O Show actor, request, decisions, human interventions and settlement evidence.

### 4.5 Supplier and finance operations

- B2B-01 A S5 Verified supplier owner, status, permitted asset and network-specific destinations.
- B2B-02 A S5 Version payout details. Changes need independent verification and invalidate affected drafts/approvals.
- B2B-03 A S1 Verify destination control or approved alternative. Show method, reviewer and date.
- B2B-04 A S5 One payable binds supplier invoice, amount, currency, due date and private attachment digest.
- B2B-05 A S1 Deduplicate UI, CSV and API obligations. Apply legitimate partial payments to remaining balance.
- B2B-06 B S5 Supplier accepts/rejects exact terms. Reaccept edits.
- B2B-07 B S5 Match signed purchase order, invoice and accepted delivery. Show mismatches before release.
- B2B-08 B S5 Define milestone amounts, revisions and remainder. Reject cumulative overpayment.
- B2B-09 B S1 Require configured evidence threshold for conditional milestones. Hold conflicts.
- B2B-10 B O CSV dry run, row errors, deduplication, batch approval digest and per-row results.
- B2B-11 C O Recurring proposals recheck budget, recipient and approval each cycle. Allow skip/stop.
- B2B-12 C S7 Role-isolated payroll rows, private payslips and reconciled employer summary.
- B2B-13 B S5 Handle disputes and pre-dispatch cancellation. Explain irreversible states and post-dispatch rights.
- B2B-14 B S5 Separate acceptance, evidence, execution and recovery deadlines. Test exact boundaries.
- B2B-15 A O Export balanced journals per obligation/leg with gross, fees, net, liabilities and transaction refs.
- B2B-16 C S5 Authenticated ERP import, durable external IDs, idempotent status and reconciled events.

### 4.6 Evidence and privacy

- EVD-01 A S10 Verify independently of dashboard. Flag missing, stale or conflicting evidence.
- EVD-02 A S2 Per-leg amount, beneficiary, state, event ID and finality even for one leg.
- EVD-03 A S2 Recompute approved action commitment from canonical inputs. Reject mutated terms.
- EVD-04 B S1 Register sources, signing identities, field mappings, validity and revocation history.
- EVD-05 B S1 Threshold of distinct eligible attestors. Identify correlated operators, reject duplicate weight.
- EVD-06 B S1 Consume stable external payment ID once across provider versions. Test concurrency.
- EVD-07 B S1 Bind evidence rule version to obligation. Define revocation/dispute handling.
- EVD-08 B S7 Disclose selected fields. Explain independently verifiable claims.
- EVD-09 R S7 Model payroll amount/timing leakage, linkability and revocation limits. No anonymity promise.
- EVD-10 R S7 Prototype recipient-bound expiring eligibility proofs with single-use claims and explicit trust assumptions.
- EVD-11 R S1 Compare zkTLS and signed provider evidence. Document limits proving real delivery.
- EVD-12 B S7 Scoped expiring auditor access with logs and revocation. Explain irreversible downloads.
- EVD-13 A S7 Consented redacted receipt strips private metadata, links and predictable IDs. Disclose public-chain visibility.

### 4.7 Liquidity and routing

- LIQ-01 C S9 Authorize funding accounts under separate mandates. Recheck revocations.
- LIQ-02 C S9 Exact weighted contributions within balances, allowances and caps. Deterministic remainder.
- LIQ-03 C S9 Redistribute shortfall only with explicit consent and remaining capacity. Otherwise hold.
- LIQ-04 C S9 Return exact eligible unused funds to actual contributors. Distinguish destination reclaim.
- LIQ-05 C S9 Require funding threshold and deadline. Demonstrate safe partial unwind.
- LIQ-06 C O Propose replenishment below reserve floor with policy, cooldown and duplicate suppression.
- LIQ-07 R O Evaluate opt-in multilateral netting with signed obligations, default handling and reproducible gross-to-net ledger.
- LIQ-08 R O Evaluate bilateral FX with signed quotes, minimum output and expiry. Claim atomicity only within proven boundaries.
- LIQ-09 C S8 Forecast from invoices, reservations and due dates. Compare errors to simple baseline.
- LIQ-10 B S8 Compare total cost/time only for equivalent asset, direction, action, finality and recovery.
- LIQ-11 B S8 Provider success, delay, unresolved count and recovery with window, sample size and explicit denominators.
- LIQ-12 C S8 Backtest against later outcomes. Abstain on weak evidence. Models never authorize spend.

### 4.8 Reliability, developer experience and operations

- REL-01 A S10 Labeled Settlement Lab with named scenarios, role switching, reset and expected outcomes.
- REL-02 A S10 Replay sanitized real record on pinned inputs. Distinguish historical, simulated and live outputs.
- REL-03 A S10 Inject provider lag/outage, failed action, stale quote and lost response. Assert precise domain result.
- REL-04 A S10 Each financial invariant needs positive/negative tests and visible receipt or ledger consequence.
- REL-05 A S10 Randomize event order, retries, rounding and concurrency. Save failing seeds and replay commands.
- REL-06 B S2 Machine-check bounded fee, split and conservation math. Document limits and uncovered assumptions.
- REL-07 A S4 Shared contract, Rust, SDK and UI preview vectors. Block unit, reason or threshold differences.
- REL-08 B S6 Rehearse historical upgrade. Compare authorization, events, balances, unresolved claims and storage.
- REL-09 A S6 Detect dependency, contract and deployment drift. Rehearse degradation and controlled restore.
- REL-10 A O Monitor Stellar storage TTL, archival and restoration. Test claim surviving archival and restart.
- REL-11 A O Handle finality delays, reorgs and indexer rewinds. Correct projections preserving audit trail.
- REL-12 A O Durable idempotency, transaction identity, replay-safe events and restart across API, worker and indexer.
- REL-13 A S3 Continuous rate-limited probes, alert owner, stale markers and recorded incident resolution.
- REL-14 C O Signed webhooks require endpoint ownership, SSRF review, replay rejection and repository 30-day retry exercise.
- REL-15 B O Versioned SDK methods and runnable proposal-to-verified-receipt example with typed failures.
- REL-16 A S6 Bind build, deployment, schema, config and proof digests. Reject substituted artifact.
- REL-17 A O Drill pause, escalation, backup restore, reconciliation and safe restart. Record recovery time and residual risk.
- REL-18 A S10 Separate offline receipt checks from fresh network verification. Offline cannot establish current finality.
- REL-19 B S10 Isolated developer sandbox credentials or local fixtures, deterministic resets, no live signing.
- REL-20 A O Revision-specific proof matrix for every enabled capability including expected failures and supported recovery.

## 5. Product design

### 5.1 Shared rules

Inspect running app first. Retain brand. Calm finance workspace, neutral backgrounds, dividers, dark readable type, one primary accent, tabular figures, monospace transaction IDs. Pair color with icon and text. Amber waiting, red failed/blocked, green verified, neutral unknown. Prioritize amount, beneficiary, status and next safe action above charts. Persistent environment badge. Separate sandbox and testnet totals.

- Public site opens with one-sentence promise, authentic example receipt and provenance, “Try a failure scenario” and “Open testnet app”. Follow with journey, directional matrix, limitations, verification and developer quickstart. Align product, security, integrations, status, privacy, terms and docs with proof.
- Desktop persistent Overview, Payments, Controls, Operations navigation. Top bar shows org, treasury, network, wallet, environment. Searchable tables, saved filters, detail panel, full-page approval/signing. No duplicated summaries or hidden critical values. Detail URLs survive refresh.
- Test 360, 390, 768, 1024 and 1440 px. Collapse mobile nav, labeled row cards, visible non-obscuring next action. Full addresses on demand and at signing. Restore wallet deep links. Separate destructive actions.
- Target WCAG 2.2 AA. Specify typography, contrast, spacing, focus order, keyboard, error summaries, announcements, reduced motion, zoom and touch targets. Test keyboard-only, actual screen reader and mobile overflow. Live updates retain focus.
- Each screen covers applicable initial, loading, empty, ready, invalid, unauthorized, stale, offline, provider unavailable, partial, unknown, rejected, successful and resumed states. Give exact copy, recovery destination, cache contents and verification time. Missing balances stay unknown.
- Reuse routes. Validate proposed additions for collisions and permissions. Per surface supply desktop/mobile wireframes, field dictionary, roles, clickable transitions, source of truth, endpoint/event mapping, refresh, telemetry and browser tests. Per button specify actor, unavailability reason, exact mutation, confirmation, signing authority and expected result.

### 5.2 Route contracts

“New” marks proposals.

- `/`, `/product`, `/how-it-works`, `/integrations` — real lifecycle, direction/asset filters, open sample proof or app. Explain unsupported combinations without offering invalid actions.
- `/demo`, `/status`, `/security` — labeled Lab, wallet-free reset, incidents, evidence revision and testnet limits. Outage reads unknown.
- `/developers`, `/docs` — role guides, runnable verifiable sandbox, version and limits. Test every link/example against release.
- `/app/onboarding`, `/app/accounts` — connect compatible wallet, authenticate, create org or accept invite, confirm network/authority. Cover absent wallet, refusal, expired invite/session, wrong chain and cross-tenant access.
- `/app/treasuries` — create/select, inspect signers and funded balances, assisted funding. Explain source, fees and spendability. Resume pending deployment once.
- `/app` overview — per-asset available, reserved, in-flight and unresolved totals link to filtered records. Explain overlaps and observation time. Prioritize approvals, exceptions and aged cases.
- `/app/policies`, `/app/policies/new` — edit limits, recipients, roles, destinations, quorum. Pass/fail previews, diff, activation request, changed constraints and pending approvals. Distinguish saved draft and enforced policy.
- `/app/suppliers`, `/app/invoices` new — verify payout, private upload, deduplicate, initiate from obligation. Show outstanding amount, reviews and destination reapproval reason.
- `/app/transfers/new` — treasury, payee, invoice, asset and supported route. Preview gross, net, fees, risk, effect and recovery before approval request. Save safe draft. Block expired/unsupported submission. No silent signing.
- `/app/approvals` — compare exact payload to approved terms, distinct signer, reasoned rejection or correction. Show collected/remaining quorum. Clear invalid approvals after edits.
- `/app/transfers`, `/app/transfers/[intentId]` — search invoice, intent or hash. Source, provider, destination, action, legs, finality, actor, uncertainty, next check, proof export. Reload server state after disconnect.
- `/app/recovery` — filter age/owner/action. Show eligible wallet, balance, exact deadline and attempts. Simulate before signing. Restrict views. No duplicate retry during reconciliation.
- `/app/agents` — scoped proposals, remaining budgets, decision history, expiry and revocation. Demonstrate precise revoked and over-limit denials.
- `/app/ledger`, `/app/audit` — reconcile, investigate discrepancies, verify receipts, role-scoped exports matching snapshot totals. Flag evidence gaps. Restrict sensitive fields.
- `/app/settings`, `/app/incidents` (incidents new) — members, admin changes, route health, controlled pause/resume with authority, reason and confirmation. Log actor, scope, time and outcome.
- Public `/verify/[receiptId]` new — intentionally shared redacted receipt or local bundle. Explain independent checks. Prevent enumeration. Distinguish expired access, incomplete proof, conflicts and unsupported versions.

### 5.3 Journey specifications

Number every step from first click to reconciled outcome. Include actor, screen, validation, API/auth, wallet prompt, storage delta, applicable transaction, event, next visible state, timeout, reversal limits and test evidence. Cover back, refresh, double-click, interrupted signing and cross-device return.

- J01 Founder connects, signs scoped challenge, creates org, invites two approvers, creates/funds treasury, confirms spendable balance. Identify Stellar versus EVM steps. Deny other org reads and approvals.
- J02 Acme example in USDC. 25,000 per transfer, 50,000/day, 30,000 outstanding, 2 of 3, 0.50% fee cap, 1,000/day per agent, approved networks only. Define day boundaries and fee basis. Label every field on-chain, service-enforced or unsupported. Never mark proposals active. Deny 25,001 and 9,000 with 22,000 outstanding.
- J03 Verify supplier, enter INV-1042, deduplicate, reserve, collect distinct approvals, recheck payload, dispatch, track delivery, reconcile. Define exact supplier payment point. Reference deposit proves only its action. Invoice closure needs separate business acceptance.
- J04 Separate payment. Destination funding, immediate capacity rejection recovery, beneficiary retry or reclaim, reconciliation. Other failures remain funded until reclaim eligibility 86,400 seconds from funding. Verify exact vault predicates and next attempt. Reclaim pays destination beneficiary. Reject non-beneficiary and duplicate payout.
- J05 Lose submit response, close browser, restart service, reopen. Hold exposure and deduplicate via durable transaction/event identity. Escalate unresolved with missing evidence. Never infer denial, failure or success.
- J06 Separate Sepolia→Stellar funding, single-use authorization, no source budget. Real OFT/ITS test tokens and supported controls only. Reject wrong direction/token and unsupported recovery via API.
- J07 After attribution and deployment gates approve three legs. Settle two, fail one, review partial totals, recover that leg only. Separate invoice from receipt. Blocked work uses labeled Lab fixture only.
- J08 Rotate approved destination, block dispatch, reverify, revise and reapprove. Demonstrate invalid attestor, duplicate evidence, conflicting delivery report and audited resolution.
- J09 Allowed, excessive and concurrent delegate requests. Revoke before dispatch. Pause one route, inspect liabilities and prove authorized recovery while new risk stops.
- J10 Fresh-machine auditor verifies export against ledger and rejects a mutated field. Public viewer sees approved fields only. Test revoked viewer, stale proof, offline and denied export.

### 5.4 Synthetic acceptance fixture

No provider price claim. Gross 10,000.000000 USDC less executed provider 8.000000 and authorized sponsor 2.000000 from proceeds yields 9,990.000000. Total fee 10.000000 (0.10%) below 50.000000 cap. Verify units and actual payers. Gas in own asset. No double deduction.

| Leg | bps | Amount | Initial → eligible reclaim |
|---|---|---|---|
| A | 6,000 | 5,994.000000 | Applied unchanged |
| B | 3,000 | 2,997.000000 | Applied unchanged |
| C | 1,000 | 999.000000 | Funded unresolved → reclaimed to C |

10,000 bps total. 8,991 applied plus 999 outstanding → 8,991 applied plus 999 reclaimed. Liability closed, third action unexecuted. Show “2 applied · 1 reclaimed”. Evaluate invoice separately. Test one-unit remainder, zero leg, duplicate recipient, insufficient net, fee just over cap, mismatched units and concurrent retry/reclaim.

## 6. Engineering decisions to freeze

- Rights by object for owner, treasury admin, maker, approver, guardian, operator, beneficiary, delegate, auditor and public viewer. API, contract and UI enforce read/create/mutate/approve/execute/export. Address duty separation, invite expiry, session binding, rotation, account switches, compromised keys and recovery authority.
- Reconcile `planning/financial/` with `spec/transitions.yaml`. Independently model obligation, intent, source transaction, provider message, destination action, leg, recovery and accounting. Each transition needs prerequisites, actor, authoritative evidence, journal before/after, retries and irreversible point. Define mixed-state precedence including unknown/disputed.
- Checked smallest-unit integers, explicit scale/asset/direction. After receipt prove gross equals fees from proceeds plus applied, reclaimed and outstanding principal. Model in-flight before receipt. Separate network costs. No silent truncation, saturation, negatives or double release. Specify requested, signed and bps relay caps and excess behavior.
- Freeze canonical encoding, domain/version, chain/contract, org/treasury, payee version, action, expiry, quote bounds, rule version, nonce and exact legs. Define refresh without resigning. Retain legacy decoding and recovery until all old obligations close with independent review.
- Freeze typed requests/responses/errors, ordered event IDs, idempotency, tenant scope, uniqueness, transaction boundaries, schema migration/rollback, finality, indexer checkpoints, worker retries, timeouts, reconciliation and outages. Map exact paths, versions and shared fixtures. Failed RPC simulation never yields synthetic signable data.
- Plan topology, least privilege, secret protection, backup/restore, observability, log redaction, retention, incident owners, on-call and safe degradation. Record service cost assumptions, RPC quotas and human wallet steps. No secrets or raw customer evidence in Git.
- Define DB compatibility windows, flags, old clients, staged rollout/rollback. Code rollback cannot reverse settlement. New deployments coexist with old claim read/recovery.

## 7. Evidence and release

- Per claim record ID, journey, environment, route, asset, direction, version, owner, expected/observed, evidence link, verification method, reviewer and limitation. Track implementation separately from fixture, simulation, local integration, historical testnet, current partial, current testnet verified, failed, blocked and unknown evidence.
- Versioned receipt includes redacted obligation ref, intent/policy digest, build/manifest, signed auth refs, scales, source event, provider/message, finality observations, destination transaction/event, balance deltas, actual fees, leg outcomes, attempts, recovery authority, time limits and reconciliation. Minimal public view, authorized audit bundle and explicit unverifiable claims. Avoid guessable metadata hashes.
- Exact clean-machine setup, versions, fixture command, offline verifier, live recheck, expected output and failure classifications. Fetch chain data independently where possible. Screenshots, transaction links, CI badges or API assertions alone insufficient. Test altered amount, wrong payee, stale config, duplicate event and missing finality.
- Unit tests per change, boundary contract/integration tests, monetary properties, concurrency, API/SDK conformance, role/mobile/accessibility browser tests, wallet refusal, restart/rollback drills. Assert exact rejection domain/reason. Infrastructure failure cannot pass negative tests.
- Post-G7 before expansion run five operator walkthroughs including two failure investigations. Require ≥4 correct independent classifications and zero false completions. Ask funds owner, outcome, remainder and safe next action. Anonymize results and reopen defects.
- Complete proof matrix retains history and pending R3. Partial burn/attestation stays partial. Fresh proof matches approved revision, route, manifest, action and bounded claim. Disable unsupported controls, publish limits, retain mandatory gaps despite approved narrower demo.
- Follow repo risk-based CI. Target local checks per milestone and relevant critical PR/integration gates for money, authorization, custody, schema, deployments and signing. No blanket worker-push CI. Per task specify risk, commands and evidence. Separate mainnet readiness, review and operator approval.

## 8. L0 deliverables

Use `planning/continuation/` or existing canonical equivalents with one path map. Link authoritative specs and ledgers. Respect digest/change control. Relative outputs below.

- `START_HERE.md` baseline, allowed work, reading order, prerequisites, architecture map, startup order, control ref and recovery.
- `baseline.md`, `sources.md` delta since brief, versioned sources, licenses, actual routes, active work, defects, conflicts and decisions.
- `features.yaml` all IDs, sources, stage, status, user, outcome, rationale, evidence, gap, dependencies, task links and release gate.
- `product/journeys.md`, `product/permissions.yaml` J01–J10 and later sequences, roles, failures, resume, approvals and exceptions.
- `ux/sitemap.md`, `ux/design-system.md`, `ux/screens/` navigation, tokens, components and section 5 specs per screen with real copy, states, wallet flows and test IDs.
- `ux/interaction-matrix.yaml` route, actor, control, prerequisite, event, mutation, feedback, allowed next actions, focus and test.
- `architecture/`, `decisions/` deployment and sequence diagrams, financial state machines, trust boundaries, interface changes, migrations, alternatives, decision and evidence.
- `verification/claims.yaml`, `verification/scenarios/` current proof matrix, fixtures, negative controls, clean-room checks, browser plan, operator trials and release checklist.
- `operations/` host bootstrap, per-machine setup, staging, rollback, incidents, manual steps, observability and restore.
- `execution/graph.yaml`, `execution/ownership.yaml` acyclic dependencies, exact read/write paths, frozen interfaces, shared owners, reviewers, independent work, merge order and critical path.
- `execution/tasks/<task-id>.md` one small packet per task per section 10 including expected diff.
- `execution/control/` section 10 records.
- `execution/prompts/` standalone L0, each responsibility, all four configurations, reviewer and worker/coordinator replacement prompts.
- `PLAN_REVIEW.md` coverage, conflicts, open decisions, effort ranges and assumptions, first ready tasks, host rehearsal and implementation release request.

Separate person-effort from elapsed time including approvals, provider availability, timelocks and independent review. Identify immediate, decision-dependent, commit-dependent and real wait tasks. Feature counts never imply progress.

## 9. Sessions and delivery order

Human host controls credentials and explicit live actions. Neutral session IDs only. One active L0 owns shared specs, interface freezes, acceptance, integration and ledger. Same operator's accounts never count as independent signers or external reviewers.

| Available sessions | Codex 1 | Codex 2 | Codex 3 | Claude 1 | Claude 2 |
|---|---|---|---|---|---|
| 2 Codex + 1 Claude | L0 | E01, E02, E03–E05 | — | E06, E07, E08 | — |
| 3 Codex + 1 Claude | L0 | E01, E02 | E03–E05 | E06, E07, E08 | — |
| 2 Codex + 2 Claude | L0 | E01, E02, E03–E05 | — | E06, E07 | E08 |
| 3 Codex + 2 Claude | L0 | E01, E02 | E03–E05 | E06, E07 | E08 |

Each cell queues responsibilities. One active write claim per session. L0 may rebalance unopened packets. Rotate separate peer review including L0-authored changes. No self-acceptance. Retain human/external gates.

### 9.1 Ownership

Reconcile with repo assignments. Expand into exact per-task paths including tests, fixtures, docs and evidence. Check globs, renames, generated outputs and shared locks. One writer per path including `crates/rail-common/` and test helpers. Frozen changes require L0 decision, compatibility review, regenerated fixtures and explicit rerelease of affected work.

- L0 shared `spec/`, planning decisions, generated bindings, root manifests/lockfiles, shared config, release metadata, control records, integration commits and cross-domain fixtures.
- E01 `crates/domain/`, `contracts/stellar/treasury-policy/` financial types, policy and authorization.
- E02 `crates/settlement/` and assigned `contracts/external/settlement/` files for claims, actions, recovery and accounting.
- E03 `crates/rail-cctp/` and assigned CCTP contracts only. No implicit E02 vault access for writes.
- E04 `crates/rail-layerzero/` and assigned OFT contracts/fixtures.
- E05 `crates/rail-axelar/` and assigned ITS contracts/fixtures.
- E06 `crates/api/`, `crates/indexer/`, `migrations/` and assigned backend operations.
- E07 `crates/agent/`, `crates/sdk/`, `packages/sdk/` and assigned examples.
- E08 `apps/web/`, assigned public docs and browser tests. Consume frozen generated types.

### 9.2 Waves

1. P0 L0 reconciles baseline/milestones, inventories scope and delivers section 8. Implementation unreleased. No live transactions.
2. H0 after authorization pin integration base, toolchain, dependencies, schemas, domain definitions, vectors, migration numbering and commands. Register sessions. Verify remote reads, assigned-ref writes only and fresh checkout. Separate clones per machine or Git worktrees (A9) locally. Isolate ports, DBs, fixtures and signing contexts. Rehearse locally if writes unavailable.
3. Wave 1 parallel disjoint domain tests, provider observations, API projections and browser flows on accepted frozen fixtures. Mocks never count as live.
4. Wave 2 merge accepted dependencies in order. Replace each fixture boundary with real implementation, compare outputs and run full single payment. Test interruptions, denial and actual recovery conditions before expansion.
5. Wave 3 independent checks, desktop/mobile, operator classification, reconciliation, support docs and human-authorized live proof. Blockers for every gap. Recheck deployment version after material changes.
6. Fully plan B/C/R. Incident-safe suppliers and S2 attribution feasibility before splits and independent recovery. Separate gates for experimental routes, private claims and complex funding. No dependent deployment on speculative success.

### 9.3 Seed graph

Examples only. Refine and split at reviewable checkpoints. Complete graph for all 131. Require accepted dependencies. F00 requires P0/H0. F01–F08 each require F00.

- F00 L0 freeze capabilities, money vectors, errors, permissions and fixture digests. Verify clean checkout.
- F01 E01 GOV-09 RISK-01 stale approval and concurrent reservations with exact balances.
- F02 E02 SET-07 EVD-02 conserve failed/applied/reclaimed funds and exclude duplicate payouts.
- F03 E03 SET-16 REL-12 match CCTP direction, message and finality. Replay lost response.
- F04 E04 SET-16 ORBLZ direction and unsupported-operation denial.
- F05 E05 SET-16 ORBAX direction and unsupported-operation denial.
- F06 E06 REL-11 REL-12 persist intent, restore interrupted indexer from shared fixtures.
- F07 E07 AGT-07 REL-07 SDK/agent match frozen policy vectors and cannot bypass authorization.
- F08 E08 J03–J05 responsive transfer, approval and recovery with labeled fixtures.
- I01 E06 after F01/F02/F03/F06 integrate real payment service. Reconcile source, message, destination and journal once after restart.
- I02 E08 after I01/F07/F08 real wallet/API rejection, resumption, receipt and eligible recovery without fixture fallback.
- I03 L0 plus peer after F04/F05/I02 cross-route conformance, independent proof review and release gaps. Missing live proof stays open.

Three sessions prioritize F01→F02→F03 and F06→F08→I01→F07 subject to dependencies. Run F04/F05 during service integration. L0 continuously reviews and publishes authorized accepted refs. Split rail/UI queues for larger groups. Provide first ready and fallback packet per session per mix.

## 10. Durable control and takeover

### 10.1 Shared records

Authorized Git remote governs across chats and machines. Reuse approved refs or propose `control/orbitra-next` for L0 scheduling, versioned integration and per-task branches. Keep control updates off product branches. Read latest remote control at start, before edits, at checkpoints and before submission. Without publishing authority mark records **local only**. Cross-machine recovery unverified until another session fetches exact checkpoint.

L0 alone writes under `execution/control/`.

- `backlog.yaml` stable feature/task IDs, priority, stage, dependency SHAs, owner, reviewer, status, risk, target gate, estimate, blocker, next action.
- `leases.yaml` task, generation, session, exact writable paths, branch, base SHA, spec digest, start, acknowledged heartbeat, UTC expiry.
- `events.jsonl` append-only transition ID, UTC time, actor, old/new status, reason, generation and evidence ref. Correct by new event.
- `blockers.md`, `decisions.md` impacted tasks, owner, options, chosen action, deadline, safe state and resume condition.
- `integration.yaml` accepted PR, reviewed and integration SHAs, spec revision, tests, reviewer, evidence path, limits and rollback.
- `status.md` or derived read-only view shows completed, active, blocked, stale, unclaimed and next-ready counts per stage plus distinct proof gaps/freshness.

Backlog → ready → claimed → in progress → review (fetchable commit) → accepted → integrated (integration SHA) → verified (all applicable evidence and independent review). Record reason and resume state for blocked, stale, superseded or reopened. Merged pending live proof stays integrated with open proof task. Time, branch names or chat never establish completion.

### 10.2 Standalone packet and checkpoint template

Fill one example per worker type. No original chat required.

- Identity — task, requirements, journeys, screens, business outcome, exclusions, stage, risk, lane, independent reviewer.
- Inputs — repo, base SHA, accepted prerequisites, exact specs/fixtures, decision refs, tools, environment, blockers.
- Claim — session, generation, branch, allowed paths, forbidden shared files, read-only dependencies and change procedure.
- Steps — ordered edits by path, interactions, data, permissions, migration, rollback, docs and minimum safe checkpoint.
- Acceptance — named applicable positive, negative, concurrent and failure tests, exact commands, expected results, evidence class, human gates and done criteria.
- Checkpoint — UTC, generation, completed steps, changed files, product SHA, published ref, remaining work, tests/commands and actual results, failing reproduction, evidence paths, open decisions, exact next action and unpushed work.
- External effects — permitted pending transaction/deployment refs, actor and last verified state. No credentials. Reconcile ambiguous effects before any retry.

Append only to task-branch `execution/checkpoints/<task-id>/g<generation>.md` under planning root or approved task-scoped equivalent. Commit product then checkpoint. Confirm authorized published head from separate checkout. L0 records observed SHA externally. No self-hash. Exclude internal checkpoints from release artifacts.

**Fictional local rehearsal.** F02/E02 generation 1 blocked, no live action. Goal prevents false completion/double payment after failed destination action. Located attempt and reclaim rules, prepared synthetic funded case. Still reproduce retry/reclaim ordering and check journal plus beneficiary balance. No test or remote commit claimed. Next read accepted recovery fixture, confirm funding time, run one second before and exactly at eligibility, compare claim and journal. Record real command, outcome, file and fetchable SHA. L0 checks checkpoint and fences generation 1 before reassignment. Absent checkpoint restarts at accepted base.

### 10.3 Claim and recovery procedure

1. Single authorized L0 checks dependencies, stale assignments and write overlap. Publish one claim fast-forward only from fetched control head. On rejection reread.
2. Worker confirms remote task, session, generation, base, paths and spec digest. Fresh branch e.g. `work/F02/g1` from accepted dependency. No shared writable checkout or direct integration edits.
3. Proposed active defaults heartbeat every 15 min via task ref/checkpoint, 45 min lease, durable checkpoint per meaningful step, before waits/handoff and every 30 min when changed. L0 acknowledges renewals. Without timers shrink packets and checkpoint before ending. Assume no background monitoring.
4. Before expiry renew or checkpoint and stop. Silence/expiry triggers investigation only. L0 fetches latest branch, checks reviews, running external effects and reachable local work. Fence old generation in ledger before reassignment. Preserve refs. Reject late updates and stale merges.
5. L0 assigns generation 2 on `work/F02/g2` at last verified compatible checkpoint. Successor diffs accepted base, checks dependency versions, reruns recorded tests, reconciles external effects, logs inherited gaps and resumes named next step. If unusable restart accepted base and label lost work. Unpushed edits may be lost.
6. Returning worker stops and supplies diff for review only. Never force-push over successor. Human operator establishes interrupted signing/deployment status before retry.
7. If L0 disappears owner designates one successor, retires previous authority and increments coordinator epoch. Reconcile history, open PRs, remote heads, active leases and integration receipts. Freeze assignments/merges until reconciled snapshot published. Unchanged valid work only within lease.
8. Rehearse in disposable local Git. Interrupt F02 after checkpoint, take over elsewhere, reproduce failure, continue F08, reject stale submission, import reviewed successor only. Reconstruct L0 from records. Report resume time, missing context, lost work and fixes. Distinguish remote validation.

### 10.4 Copyable prompts

**Planner** — Read full brief, repo instructions and release records. Reconcile all 131 requirements and ten sources. Deliver section 8 including complete UX, proof gates, 3–5 session packets, persistent records and recovery rehearsal. Resolve routine choices, protect work, report blockers and stop before implementation.

**Released worker** — Fetch authorized control/integration refs. Read START_HERE, task, lease, instructions, accepted prerequisites and last checkpoint. Confirm generation and writable paths. Stay within claim. Test each milestone, publish authorized checkpoints, report actual results and request independent review. Stop affected work on stale ownership, changed interfaces or uncertain external state. Leave next exact action.

**Successor** — Verify remote ledger, generation and successor branch. Inspect inherited checkpoint/diff, rerun checks, reconcile transactions before edits. Record recovered and missing work. Resume unfinished steps only. Reject prior-generation directions and never repeat uncertain transactions.

**Reviewer** — Check submitted SHA against accepted base, lease, requirements and frozen specs. Reproduce tests on clean checkout. Challenge permissions, conservation, failure labels, rollback and evidence. Report defects by task/file. Separate missing proof from verified failure. Explicitly accept or request changes. Never approve own work.

## 11. Planning exit checklist

- [ ] All 131 rows satisfy sections 4 and 8 including deferrals. All ten sources lead to local tests.
- [ ] Every enabled route/control maps authorized actor, real dependency, persisted state, denial, recovery and evidence consistently across UI/API/SDK/docs/claims.
- [ ] J01–J10 cover desktop, mobile, wallet, interruptions and negatives. Every screen has copy, states, permissions and tested next action. No fictional success or silent mocks.
- [ ] Exact-unit accounting for success, rejection, partial, unknown, retry, reclaim, dispute and expiry. Legacy liabilities serviceable.
- [ ] Bounded packets per section 10, dependency commits or pending gates, acyclic graph, disjoint concurrent writes.
- [ ] Each staffing mix has startup, ready queues, serialized shared edits and clean setup. Chat-free replacement rehearsal evidence or precise blocker attached.
- [ ] Separate planned, implemented, integrated and proven status. Each proof gap has owner and next step. Identify critical checks and manual actions.
- [ ] Return actual plan paths, first usable flow, strongest remaining failure mode, blockers, start order, first tasks, copyable session prompts, rehearsal result and exact release approval needed. Planning grants no implementation/deployment permission.

## Appendix • pinned sources

- A0 [Orbitra](https://github.com/Zerovant-Labs/orbitra)
- A1 [Orbitra 6f522971](https://github.com/Zerovant-Labs/orbitra/tree/6f522971957bb5cc578a1d0421f6bba778f0e509)
- A2 [supported routes](https://github.com/Zerovant-Labs/orbitra/blob/6f522971957bb5cc578a1d0421f6bba778f0e509/docs/SUPPORTED_ROUTES.md)
- A3 [proof index](https://github.com/Zerovant-Labs/orbitra/blob/6f522971957bb5cc578a1d0421f6bba778f0e509/docs/hackathon/proof-index.md)
- A4 [Circle Stellar forwarding](https://developers.circle.com/cctp/references/stellar)
- A5 [Circle interfaces](https://developers.circle.com/cctp/references/stellar-contracts)
- A6 [Stellar](https://developers.stellar.org/docs)
- A7 [LayerZero](https://docs.layerzero.network/)
- A8 [Axelar](https://docs.axelar.dev/)
- A9 [Git worktrees](https://git-scm.com/docs/git-worktree)

- S1 [PugarHuda/titian](https://github.com/PugarHuda/titian/blob/829e00f030b553c8f014f98a60c4d8dab05ba1cc/contracts/ramp/src/lib.rs#L1116-L1220)
- S2 [NunaLabsDev/clearrail](https://github.com/NunaLabsDev/clearrail/blob/b00f816cfbe2fd23bc4e790e0fb2a1bc9a463f06/contracts/clearrail/src/lib.rs#L279-L526)
- S3 [midasbal/Astro-la-Vista](https://github.com/midasbal/Astro-la-Vista/blob/5848fe6425074909271500738422fed23dc3796a/contracts/exit-policy/src/decision.rs#L64-L96)
- S4 [emirmusakaraduman/AegisFi](https://github.com/emirmusakaraduman/AegisFi/blob/665f1f939a1732e4d9d1f56d9b7b3866c281a8b4/contracts/aegis-adapter/src/price.rs#L225-L261)
- S5 [emresensoy/SteBriTra](https://github.com/emresensoy/SteBriTra/blob/480cddb05e36bbf1319b483c91659f72ceea5f80/contracts/machine-wallet/src/lib.rs#L324-L540)
- S6 [Caneryy/prova](https://github.com/Caneryy/prova/blob/9e8ab5cc0de1376baab83fedb0fd92643c097aa2/src/rehearse.rs#L218-L262)
- S7 [MuhamadHamzah/VeilCash](https://github.com/MuhamadHamzah/VeilCash/blob/86310f4f9babc1994800bf39a48d9cb5a04d04cb/contracts/veilcash_vault/src/lib.rs#L447-L528)
- S8 [subheeksh5599/plasticity](https://github.com/subheeksh5599/plasticity/blob/8d332ddf619359c48fa66ffde0010df98dd9e383/contracts/pool/src/lib.rs#L678-L705)
- S9 [nightloom-dev/standby](https://github.com/nightloom-dev/standby/blob/fdc3277c369a7f1793f78dfaca615dff4e5bc751/contracts/line/src/spend.rs)
- S10 [r0bops/SoroBox](https://github.com/r0bops/SoroBox/blob/aa484dfecd562bb4c8ee6fc14c14eda6e02d8833/src/core/evidence.ts#L91-L125)

Second pass — [ClearRail math](https://github.com/NunaLabsDev/clearrail/blob/b00f816cfbe2fd23bc4e790e0fb2a1bc9a463f06/crates/clearrail-math/src/lib.rs), [AegisFi parity](https://github.com/emirmusakaraduman/AegisFi/blob/665f1f939a1732e4d9d1f56d9b7b3866c281a8b4/contracts/aegis-adapter/src/test/parity.rs), [prova gate](https://github.com/Caneryy/prova/blob/9e8ab5cc0de1376baab83fedb0fd92643c097aa2/gate/src/lib.rs), [SoroBox evidence tests](https://github.com/r0bops/SoroBox/blob/aa484dfecd562bb4c8ee6fc14c14eda6e02d8833/src/core/evidence.test.ts).
