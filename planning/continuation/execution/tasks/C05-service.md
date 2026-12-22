# C05-service · Persist and enforce mandated funding

E06 · C · C2 · 6 active hours · C05 · peer E01 on a distinct session · J07

Read START_HERE.md, execution/prompts/E06.md, graph.yaml row C05-service, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after T-LIQ01, T-LIQ02, T-LIQ03, T-LIQ04, T-LIQ05, T-LIQ06. Accept after T-LIQ01, T-LIQ02, T-LIQ03, T-LIQ04, T-LIQ05, T-LIQ06. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/api/src/c05.rs`
- `crates/api/src/main.rs`
- `crates/api/src/pg.rs`
- `migrations/0027_r4_c05.sql`
- `tests/e06/E06-D.rs`
- `evidence/r4/tasks/C05-service.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/C05-service/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Persist and enforce mandated funding. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the service. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- LIQ-01 · Authorize funding accounts under separate mandates. Recheck revocations. Mandates bind each exact source and asset. Revoked contributor cannot participate even after a successful preview.
- LIQ-02 · Exact weighted contributions within balances, allowances and caps. Deterministic remainder. For weights 1:2 and amount 10 allocate 3 and 7 using bounded remainders. If cap 6 on second, raise uncovered 1 before redistribution.
- LIQ-03 · Redistribute shortfall only with explicit consent and remaining capacity. Otherwise hold. Refuse shortfall transfer to another contributor without explicit redistribution permission and sufficient leftover capacity.
- LIQ-04 · Return exact eligible unused funds to actual contributors. Distinguish destination reclaim. Return unused 3 to actual contributor in original asset with one refund event. Destination reclaim cannot satisfy a source refund.
- LIQ-05 · Require funding threshold and deadline. Demonstrate safe partial unwind. Threshold 100 by T. At T with 99, prevent dispatch and unwind eligible commitments once. Unknown submissions stay held.
- LIQ-06 · Propose replenishment below reserve floor with policy, cooldown and duplicate suppression. Cross floor once to create proposal. Repeated probes within 3600s produce none. Revalidate policy and pending receipts.

Run `bash scripts/verify-worker.sh E06` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/C05-service.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
