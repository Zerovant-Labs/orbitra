# T-EVD10 · Prototype recipient-bound expiring eligibility proofs with single-use claims and explicit trust assumptions.

E02 · R · C2 · 6 active hours · R03 · peer E08 on a distinct session · J10

Read START_HERE.md, execution/prompts/E02.md, graph.yaml row T-EVD10, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after GATE-B07. Accept after GATE-B07. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `docs/research/EVD-10.md`
- `tests/e02/EVD-10.json`
- `evidence/r4/tasks/T-EVD10.json`
- `evidence/r4/cases/EVD-10.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/T-EVD10/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Prototype recipient-bound expiring eligibility proofs with single-use claims and explicit trust assumptions.. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Test synthetic recipient, expiry, approved eligibility root and unique nullifier. No-go on reuse, substitution, censorship ambiguity or unavailable review.

- EVD-10 · Prototype recipient-bound expiring eligibility proofs with single-use claims and explicit trust assumptions. Test synthetic recipient, expiry, approved eligibility root and unique nullifier. No-go on reuse, substitution, censorship ambiguity or unavailable review.

Run `bash scripts/verify-worker.sh E02 && python3 -m json.tool tests/e02/EVD-10.json >/dev/null` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/T-EVD10.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
