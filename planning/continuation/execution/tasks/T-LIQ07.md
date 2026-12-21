# T-LIQ07 · Evaluate opt-in multilateral netting with signed obligations, default handling and reproducible gross-to-net ledger.

E02 · R · C2 · 6 active hours · R04 · peer E08 on a distinct session · J03

Read START_HERE.md, execution/prompts/E02.md, graph.yaml row T-LIQ07, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after GATE-B08. Accept after GATE-B08. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `docs/research/LIQ-07.md`
- `tests/e02/LIQ-07.json`
- `evidence/r4/tasks/T-LIQ07.json`
- `evidence/r4/cases/LIQ-07.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/T-LIQ07/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Evaluate opt-in multilateral netting with signed obligations, default handling and reproducible gross-to-net ledger.. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Reproduce signed participant gross and net ledgers with zero per-asset residual. No-go if default loss allocation or consent is ambiguous.

- LIQ-07 · Evaluate opt-in multilateral netting with signed obligations, default handling and reproducible gross-to-net ledger. Reproduce signed participant gross and net ledgers with zero per-asset residual. No-go if default loss allocation or consent is ambiguous.

Run `bash scripts/verify-worker.sh E02 && python3 -m json.tool tests/e02/LIQ-07.json >/dev/null` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/T-LIQ07.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
