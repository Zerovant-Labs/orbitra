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

