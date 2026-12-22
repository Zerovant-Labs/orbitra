# T-RISK05 · Bound supplier/counterparty exposure across outstanding invoices.

E06 · B · C2 · 6 active hours · B03 · peer E01 on a distinct session · J02 J08

Read START_HERE.md, execution/prompts/E06.md, graph.yaml row T-RISK05, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after GATE-B02, T-RISK04. Accept after GATE-B02, T-RISK04. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/api/src/b03.rs`
- `crates/api/src/main.rs`
- `crates/api/src/pg.rs`
- `tests/e06/E06-D.rs`
- `evidence/r4/tasks/T-RISK05.json`
- `evidence/r4/cases/RISK-05.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/T-RISK05/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Bound supplier/counterparty exposure across outstanding invoices.. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Two open invoices for one supplier share exposure. A disputed allocation cannot free room for a duplicate supplier alias.

- RISK-05 · Bound supplier/counterparty exposure across outstanding invoices. Two open invoices for one supplier share exposure. A disputed allocation cannot free room for a duplicate supplier alias.

Run `bash scripts/verify-worker.sh E06` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/T-RISK05.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
