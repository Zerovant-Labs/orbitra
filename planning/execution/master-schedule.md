# December readiness
Plan approval precedes hour zero. Target 18 Dec 2026 12:00 UTC (17:30 IST). H120 = Dec 23 17:30 IST. H168 = Dec 25 17:30 IST. Preserve 26–27 Dec for submission and review. Hard internal readiness before Dec 28 IST. Latest H0 retaining full modeled contingency and a small margin is Dec 20 12:00 UTC. Founder escalation on any slip beyond. The founder waived the organizer cutoff check in B05. These dates are the internal schedule.

Peak eight concurrent starts at H8. Elapsed task blocks include six active hours and two for review and handoff. Operators must reserve live windows in advance. Do not compress verification to meet dates. Recalculate earliest/latest times from actual accepted commits after each merge. The longest path is H0 → E08 A/B/C/D → G5 → G6 → G7 (120h). E04/E05 finish H72 with 16h project float, but G4 still targets H72. E01 and E03 local scope can proceed on frozen fixture interfaces. Require E02-B conformance to accepted E01-B and E06-B conformance to E04-A/E05-A at their joins. E01-C consumes E03/04/05-A interfaces, never live results. E04/05-P may build against those interfaces concurrently. The G2 simulation gate covers the accepted E03-P source and requires the other two route prerequisites. E04/05-B wait for approval of their own wire-up. E02-C and E07-B develop locally before their integration joins. No circular dependency on merged consumer code.

| Milestone | Work packets | From | Through | Accept also | Exit |
|---|---|---|---|---|---|
| E01-A | Canonical amounts, identity and digest vectors | 8 | 16 | local + reviewed PR | Reject fractional dust and prove identical digest across clients |
| E01-B | Policy store and role bootstrap / Approval and cap contention | 16 | 32 | local + reviewed PR | Two simultaneous 2-unit requests against 3 units yield one hold |
| E01-C | Atomic dispatch and nested signer trees | 32 | 40 | local + reviewed PR | Reject stale authority and prove debit and nonce commit together |
| E02-A | Evidence reducer and double-entry replay | 8 | 16 | local + reviewed PR | Replay every transition twice with identical ending totals |
| E02-B | Vault nonce and receipt proof / Reference deposit credit and withdrawal | 16 | 32 | E01-B | Prove malformed proof and mismatched credit roll back |
| E02-C | Claim contention and pause / Approved action and evidence review | 32 | 48 | E03-B, E06-B | Exactly one payout after competing retry and reclaim |
| E03-A | Circle binary parsing / Fee and route fixtures | 8 | 24 | local + reviewed PR | Reject domain swap, dust, wrong hook or fee |
| E03-P | Soroban burn authorization / Sepolia forwarder payload and mint preparation | 24 | 40 | local + reviewed PR | Simulation matches frozen addresses and amounts |
| E03-B | Operator-authorized funding and outbound proof / Reconcile deposit and controlled failure | 40 | 56 | local + reviewed PR | Live cases L02 to L04 independently linked |
| E04-A | OFT decimals and capability / Native fee options / Packet proof fixtures | 8 | 32 | local + reviewed PR | Reject dead verifier, wrong peer and precision loss |
| E04-P | Stellar lock adapter / EVM remote OFT without free mint | 32 | 48 | local + reviewed PR | Verify peer wiring and zero unauthorized supply |
| E04-B | Operator deployment readbacks / Live token movement / Supply and GUID reconciliation | 48 | 72 | local + reviewed PR | L06 proves lock and exact remote mint |
| E05-A | ITS token and salt / Trusted chain and fees / Command fixtures | 8 | 32 | local + reviewed PR | Reject unsupported chain and spoofed manager |
| E05-P | ITS adapter and identity / Remote registration checks | 32 | 48 | local + reviewed PR | Token IDs and both managers agree |
| E05-B | Operator deployment proof / Live ITS transfer / Supply and destination reconciliation | 48 | 72 | local + reviewed PR | L07 proves actual burn and matched mint |
| E06-A | Fresh DB and tenant isolation / Authentication and API route registration | 8 | 24 | local + reviewed PR | Two-tenant tests pass and every H operation resolves |
| E06-B | Durable inbox and checkpoints / Projection and outbox / Financial HTTP handlers | 24 | 48 | E04-A, E05-A | Kill mid-write and recover without double dispatch |
| E06-C | Ledger and report snapshots / Health and incident metrics / Restore and reconciliation drill | 48 | 72 | G3, G4 | Cold restore yields accepted postings and evidence roots |
| E07-A | SDK transport and typed errors / Deterministic deficit planner | 8 | 24 | local + reviewed PR | Fixture request conformance and bounded deficit |
| E07-B | Proposal grants / Polling and idempotency / API integration | 24 | 48 | E06-B | Expired grants and stale quotes cannot execute |
| E07-C | Read-only developer examples / Controlled signing example / Agent and API walkthrough | 48 | 72 | E06-C | Both clients independently read same finalized outcome |
| E08-A | Layout and tokens / Public surfaces / Documentation renderer | 8 | 32 | local + reviewed PR | All public routes keyboard reachable with truthful fixture labels |
| E08-B | Onboarding and policies / Agent and transfer forms / Approvals and signing / Recovery, ledger and audit | 32 | 64 | local + reviewed PR | All 15 private routes and negative states work with fixtures |
| E08-C | Wallet authority and review / Service integration / Real browser walkthrough | 64 | 88 | local + reviewed PR | Chain switch blocks signing, reload restores actual outcome |
| E08-D | Final evidence, docs, accessibility and links | 88 | 96 | local + reviewed PR | Public proof links, copy and walkthrough match release matrix |
