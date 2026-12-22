# GATE-R04 · Review netting and FX

L0 · R · C2 · 3 active hours · R04 · peer E01 on a distinct session · J03

Read START_HERE.md, execution/prompts/L0.md, graph.yaml row GATE-R04, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after T-LIQ07, T-LIQ08. Accept after T-LIQ07, T-LIQ08. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `evidence/lead/r4/R04.md`
- `evidence/r4/tasks/GATE-R04.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/GATE-R04/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Review netting and FX. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Independently reproduce each named case. Record denied and unknown outcomes. Research requires signed go/no-go and never enables a route.

- LIQ-07 · Evaluate opt-in multilateral netting with signed obligations, default handling and reproducible gross-to-net ledger. Reproduce signed participant gross and net ledgers with zero per-asset residual. No-go if default loss allocation or consent is ambiguous.
- LIQ-08 · Evaluate bilateral FX with signed quotes, minimum output and expiry. Claim atomicity only within proven boundaries. Compare both legs to signed minimums, deadlines and failure domains. No atomicity claim if either leg can commit alone.

Run `python3 planning/continuation/validate.py` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/GATE-R04.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
