# C04-service · Persist and enforce enterprise imports

E06 · C · C2 · 6 active hours · C04 · peer E01 on a distinct session · J03 J10

Read START_HERE.md, execution/prompts/E06.md, graph.yaml row C04-service, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after T-B2B11, T-B2B12, T-B2B16, T-REL14. Accept after T-B2B11, T-B2B12, T-B2B16, T-REL14. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/api/src/c04.rs`
- `crates/api/src/main.rs`
- `crates/api/src/pg.rs`
- `migrations/0026_r4_c04.sql`
- `tests/e06/E06-D.rs`
- `evidence/r4/tasks/C04-service.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/C04-service/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Persist and enforce enterprise imports. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the service. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- B2B-11 · Recurring proposals recheck budget, recipient and approval each cycle. Allow skip/stop. Generate one proposal per period, skip next then stop. No automatic dispatch. Recheck supplier, funding and quorum each period.
- B2B-12 · Role-isolated payroll rows, private payslips and reconciled employer summary. Employee sees own payslip only. Administrator sees aggregate equal to sum of permitted rows. Reject another employee ID and unauthorized export.
- B2B-16 · Authenticated ERP import, durable external IDs, idempotent status and reconciled events. Replay same signed ERP ID and identical body to obtain existing obligation. Reject conflicting payload and reconcile out-of-order events.
- REL-14 · Signed webhooks require endpoint ownership, SSRF review, replay rejection and repository 30-day retry exercise. Verify endpoint ownership. Block local/private targets and redirects. Reject replayed signatures. Rehearse full 30-day retry policy with accelerated clock.

Run `bash scripts/verify-worker.sh E06` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/C04-service.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
