# B02-service · Persist and enforce limits and holds

E06 · B · C2 · 6 active hours · B02 · peer E01 on a distinct session · J02 J09

Read START_HERE.md, execution/prompts/E06.md, graph.yaml row B02-service, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after T-GOV10, T-GOV11, T-GOV12, T-GOV14, T-GOV15, T-GOV16, T-GOV17, T-GOV18. Accept after T-GOV10, T-GOV11, T-GOV12, T-GOV14, T-GOV15, T-GOV16, T-GOV17, T-GOV18. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/api/src/b02.rs`
- `crates/api/src/main.rs`
- `crates/api/src/pg.rs`
- `migrations/0015_r4_b02.sql`
- `tests/e06/E06-D.rs`
- `evidence/r4/tasks/B02-service.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/B02-service/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Persist and enforce limits and holds. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the service. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- GOV-10 · Define organization, treasury and role inheritance. Negative-test tenant/object boundaries. Member of org A guessing org B object receives 404. A treasury viewer cannot inherit signer powers from organization membership.
- GOV-11 · Enforce department allocations under treasury ceiling. Show both remaining balances. Treasury 100, department 40, used 35. Reserve 5 once. Next atom fails department even with spare parent budget.
- GOV-12 · Rolling 24h spend includes reservations. Test exact edge. Count dispatches in (now−86400,now] and active holds once. Exclude exact left boundary. Race a hold at midnight against a prior-day spend.
- GOV-14 · Aggregate beneficiary exposure across aliases and split payments. Aliases map to one verified supplier identity. Two 60 payments exceed 100 aggregate. Missing identity blocks beneficiary-dependent approval.
- GOV-15 · Share delegate parent cap. Concurrent requests cannot exceed it. Two delegates share parent 100. Reserve 60 then reject 41, including parallel proposals with individual caps above 41.
- GOV-16 · Quorum by amount/risk. Test boundaries and cumulative split evasion. Require heightened quorum at cumulative 100. Split 60+40 triggers the same threshold as 100. Recheck immediately before dispatch.
- GOV-17 · Reserve, partially capture, release and expire holds. Reconcile uncaptured amount once. Hold 100, capture 40, expire 60 once. Reject capture of 61 and duplicate release. Unknown dispatch prevents expiry release.
- GOV-18 · Two independent approvals per exact expiring single-use exception. Preserve hard bans. Exception names one soft rule and exact digest. Two disjoint reviewers before expiry consume once. Never override asset ban, wrong payee or insufficient funds.

Run `bash scripts/verify-worker.sh E06` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/B02-service.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
