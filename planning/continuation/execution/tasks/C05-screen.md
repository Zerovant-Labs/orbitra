# C05-screen · Expose consent, limits and proof for mandated funding

E08 · C · C2 · 6 active hours · C05 · peer E01 on a distinct session · J07

Read START_HERE.md, execution/prompts/E08.md, graph.yaml row C05-screen, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after C05-SDK. Accept after C05-SDK. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `apps/web/src/client.ts`
- `apps/web/src/ui/app-shell.tsx`
- `apps/web/src/ui/views/c05.tsx`
- `docs/ROADMAP.md`
- `tests/e08/E08-E.spec.ts`
- `evidence/r4/tasks/C05-screen.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/C05-screen/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Expose consent, limits and proof for mandated funding. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the screen. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- LIQ-01 · Authorize funding accounts under separate mandates. Recheck revocations. Mandates bind each exact source and asset. Revoked contributor cannot participate even after a successful preview.
- LIQ-02 · Exact weighted contributions within balances, allowances and caps. Deterministic remainder. For weights 1:2 and amount 10 allocate 3 and 7 using bounded remainders. If cap 6 on second, raise uncovered 1 before redistribution.
- LIQ-03 · Redistribute shortfall only with explicit consent and remaining capacity. Otherwise hold. Refuse shortfall transfer to another contributor without explicit redistribution permission and sufficient leftover capacity.
- LIQ-04 · Return exact eligible unused funds to actual contributors. Distinguish destination reclaim. Return unused 3 to actual contributor in original asset with one refund event. Destination reclaim cannot satisfy a source refund.
- LIQ-05 · Require funding threshold and deadline. Demonstrate safe partial unwind. Threshold 100 by T. At T with 99, prevent dispatch and unwind eligible commitments once. Unknown submissions stay held.
- LIQ-06 · Propose replenishment below reserve floor with policy, cooldown and duplicate suppression. Cross floor once to create proposal. Repeated probes within 3600s produce none. Revalidate policy and pending receipts.

Run `bash scripts/verify-worker.sh E08` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/C05-screen.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
