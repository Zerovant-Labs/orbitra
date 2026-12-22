# T-RISK07 · Set oracle age, source minimum and disagreement tolerance. Block dependent decisions if unknown.

E06 · B · C2 · 6 active hours · B03 · peer E01 on a distinct session · J02 J08

Read START_HERE.md, execution/prompts/E06.md, graph.yaml row T-RISK07, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after GATE-B02, T-RISK05. Accept after GATE-B02, T-RISK05. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/api/src/b03.rs`
- `crates/api/src/main.rs`
- `crates/api/src/pg.rs`
- `tests/e06/E06-D.rs`
- `evidence/r4/tasks/T-RISK07.json`
- `evidence/r4/cases/RISK-07.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/T-RISK07/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Set oracle age, source minimum and disagreement tolerance. Block dependent decisions if unknown.. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Require two independent sources, age at most 60s and spread at most 50 bps of lower positive price. Fail stale, correlated and divergent pairs.

- RISK-07 · Set oracle age, source minimum and disagreement tolerance. Block dependent decisions if unknown. Require two independent sources, age at most 60s and spread at most 50 bps of lower positive price. Fail stale, correlated and divergent pairs.

Run `bash scripts/verify-worker.sh E06` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/T-RISK07.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
