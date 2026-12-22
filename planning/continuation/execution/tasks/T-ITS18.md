# T-ITS18 · Independently assess ITS claim custody and failure evidence

E05 · R · C2 · 6 active hours · R01 · peer E08 on a distinct session · J06

Read START_HERE.md, execution/prompts/E05.md, graph.yaml row T-ITS18, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after TRIAL. Accept after TRIAL. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `docs/research/ITS18.md`
- `tests/e05/ITS18.json`
- `evidence/r4/tasks/T-ITS18.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/T-ITS18/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Independently assess ITS claim custody and failure evidence. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Reject GMP-only evidence. Require authenticated mint, isolated liability and replay-safe disposition on an owned fixture.

- SET-18 · Research OFT and ITS recovery separately. Hide controls until each proven. Produce separate OFT and ITS custody diagrams and failure traces. No-go if no authenticated isolated claim with an exact one-time payout.

Run `bash scripts/verify-worker.sh E05 && python3 -m json.tool tests/e05/ITS18.json >/dev/null` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/T-ITS18.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
