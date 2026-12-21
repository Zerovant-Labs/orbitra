# Release and control protocol

Use one active coordinator. Sessions are slots, never people or financial signer identities. One leased packet per slot. Read graph.yaml as the authoritative edge table, ownership.yaml as default-deny file map and schedules.yaml as resource-constrained queues in active hours. Each schedule lists earliest start/end, latest start and slack relative to the final portfolio finish. CriticalCore is the chain to I03 including serial work. A new assignment requires recomputation if timing, ownership or dependencies change.

|Mix|S0|S1|S2|S3|S4|Core hours|Portfolio hours|
|---|---|---|---|---|---|---:|---:|
|2C1L|Codex L0|Codex E01–05|Claude E06–08|—|—|143|690|
|3C1L|Codex L0|Codex E01–02|Codex E03–05|Claude E06–08|—|143|684|
|2C2L|Codex L0|Codex E01–05|Claude E06–07|Claude E08|—|112|587|
|3C2L|Codex L0|Codex E01–02|Codex E03–05|Claude E06–07|Claude E08|107|579|

37 core packets, 217 active person-hours before review. Entire register including gated designs and research 1064. Planning bounds use 0.75–1.5 × each estimate. Additional review budget 1–2 hours per packet plus 4–8 hours at each release gate. Human approval, tool provisioning, provider outages and chain waits are elapsed constraints. The 24-hour reclaim boundary and B timelocks cannot be compressed for live evidence. These are scheduling estimates, no delivery guarantee. Never cut a financial check to meet the historical 120h target.

~~~mermaid
flowchart TD
 P0[Signed G0-R4] --> H0 --> F00
 F00 --> F01 & F02 & F03 & F04 & F05 & F06 & F07 & F08
 F01 --> A11 --> A12 --> A13
 F03 --> A31 --> A62
 F02 --> A21 --> A22
 F06 --> A61 --> A63 --> A64 --> A65 --> A66 --> A67 --> A68
 F07 --> A71 --> A73
 F07 --> A72
 F08 --> A81 & A82
 A82 --> A83 --> A85
 A81 --> A84 --> A85
 A12 & A22 & A62 & A66 & A73 --> I01
 I01 & A68 & A72 & A85 --> I02
 I02 & A13 & F04 & F05 --> I03
 I03 --> G7[Human gates and G7] --> TRIAL
 TRIAL --> B01 & B05 & B09 & R01
 B01 --> B02 & B07
 B02 --> B03 & B04
 B05 & B01 --> B06
 B04 & B07 --> B08
 B06 --> C01 & C05
 B03 --> C02 --> C05
 B04 & B09 --> C03
 B08 --> C04 & C06 & R04
 B04 --> R02
 B07 --> R03
~~~

Diagram is a dependency overview. The schedule uses the union of requires (start) and accept_after (merge), conservatively waiting for both, with same-slot serialization. F04/05 may start independently before F03. A12 may start before A31. Acceptance waits for both. L0 reviews as candidates arrive. Freeze a shared dependency only at a reviewed integration SHA. Use additive migrations in numeric order, reserve absent future numbers, never advance schema past an unreviewed dependency. Split an over-eight-hour packet only through a versioned L0 adjustment with paths, inputs and evidence carried forward.

## Assignment transactions

1. Before every claim, edit, checkpoint and submission fetch current control and integration references. Until publishing is authorized, records are local only. No worker edits the control tree. Reject lease if absent, expired, wrong generation/epoch, stale digest, unresolved dependency SHA or write overlap including rename sources, tests, generated files and locks.
2. L0 reads current accepted dependency heads, verifies reviewed ancestry, calculates intersection of file sets and publishes one fast-forward claim. Record task, epoch, generation, session, branch, base SHA, dependency SHAs, plan and spec digests, allowed paths, UTC start, acknowledged heartbeat and expiry in leases.yaml. On rejection reread and recalculate. Exact task-local checkpoint is the only extra writable path.
3. States backlog → ready → claimed → in_progress → review → accepted → integrated → verified. Map legacy NOT_STARTED to backlog, READY to ready, IN_PROGRESS to claimed or in_progress, REVIEW to review and ACCEPTED to accepted. FAILED becomes reopened with reason. BLOCKED and EXCEPTION_APPROVED require blocker and signed exception history. Stale, superseded and reopened are explicit transitions. Proof may remain pending after merge.
4. Append events.jsonl with id, utc, actor, generation, previous, state, reason, evidence and next. Include task and epoch for worker events. Never rewrite an event. Record reviewer, candidate, reviewed merge SHA, accepted integration SHA, risk, proof, limits and rollback in integration.yaml. Refresh status and backlog from recorded facts. Control commits stay on control/orbitra-next after H0. Reject control or lease records in product PRs.
5. Follow planning/verification/ci-policy.md subject to current review.yml. Trust the base classifier, full PR diff and final merge candidate. C0/C1 local checks plus review, C2 named affected suites, no worker push CI. Unknown file blocks pending mapping. Draft has no heavy checks. Require terminal orbitra-accept for eligible non-drafts, including NOT_REQUIRED for noncritical. Missing, failed or cancelled applicable checks block. Record separate C2 gate batches for G3–G6. Never run live financial operations in CI.
6. Commit only exact leased files. Publish only when authorized. Independent reviewer reruns tests against fresh checkout, checks SHA and acceptance criteria. Reject own work even on another account. Human control and external review remain separate. L0 alone integrates reviewed candidates. A changed interface requires ADR, digest, regenerated vectors, stale lease fence and re-release. No force pushes.
7. Heartbeat 15 min, 45 min lease. Append checkpoint after each milestone, before waiting and at most every 30 min while changed. Expiry triggers investigation, never silent takeover. Check refs, accessible local work, open reviews and human-recorded external effects. Fence prior generation before assigning a fresh branch from the last verified checkpoint. Accept a returning worker's diff only as review material. No ambiguous broadcast is retried. If L0 disappears, the owner retires its authority and designates a new epoch. Freeze claims and merges until the successor records and publishes the reconciled snapshot.

## Future group semantics

Each T packet is one requirement with an executable acceptance prescription. B/C service, SDK and screen convergence follow primary packets. Their scope is the listed feature set and named journeys. E06 serializes new server actions through typed scoped operations. All future capability flags default off. A same-session queue is never concurrent. Independent research reports cannot authorize a feature.

B01 administers signer epochs, veto and 24h delay. B02 adds rolling windows, parent and departmental holds. B03 depends on verifiable exposure and price observations. B04 limits machine orders. B05 tests unique inbound attribution. B06 isolates leg effects. B07 gates external evidence. B08 handles supplier terms and CSV. B09 covers comparison and developer checks. C01 requires separately approved market and corridor. C02 stress and valuation precede C05 contributor mandates. C03 is proposal-only. C04 excludes payroll enablement without R03 privacy review. C06 forecasts cannot sign. R01 separates OFT and ITS. R02 sandbox has no live network. R03 tests disclosure limits. R04 models both default and settlement risk. Go requires successful named cases, proof and separate owner release. Otherwise record no-go and leave hidden.
