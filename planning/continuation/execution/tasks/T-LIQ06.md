# T-LIQ06 · Propose replenishment below reserve floor with policy, cooldown and duplicate suppression.

E07 · C · C2 · 6 active hours · C05 · peer E01 on a distinct session · J07

Read START_HERE.md, execution/prompts/E07.md, graph.yaml row T-LIQ06, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after GATE-B06, GATE-C02, T-LIQ05. Accept after GATE-B06, GATE-C02, T-LIQ05. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/agent/src/lib.rs`
- `crates/sdk/src/lib.rs`
- `packages/sdk/src/index.ts`
- `tests/e07/E07-C.rs`
- `evidence/r4/tasks/T-LIQ06.json`
- `evidence/r4/cases/LIQ-06.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/T-LIQ06/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Propose replenishment below reserve floor with policy, cooldown and duplicate suppression.. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Cross floor once to create proposal. Repeated probes within 3600s produce none. Revalidate policy and pending receipts.

- LIQ-06 · Propose replenishment below reserve floor with policy, cooldown and duplicate suppression. Cross floor once to create proposal. Repeated probes within 3600s produce none. Revalidate policy and pending receipts.

Run `bash scripts/verify-worker.sh E07` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/T-LIQ06.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
