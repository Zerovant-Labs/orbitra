# C01-screen · Expose consent, limits and proof for protocol and corridor

E08 · C · C2 · 6 active hours · C01 · peer E01 on a distinct session · J06

Read START_HERE.md, execution/prompts/E08.md, graph.yaml row C01-screen, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after C01-SDK. Accept after C01-SDK. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `apps/web/src/client.ts`
- `apps/web/src/ui/app-shell.tsx`
- `apps/web/src/ui/views/c01.tsx`
- `docs/ROADMAP.md`
- `tests/e08/E08-E.spec.ts`
- `evidence/r4/tasks/C01-screen.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/C01-screen/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Expose consent, limits and proof for protocol and corridor. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the screen. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- SET-12 · Integrate one reviewed external deposit protocol. Prove beneficiary credit by balance delta. Require one human-approved protocol deployment with independently queried beneficiary share increase. Missing authenticated market or unchanged credit fails qualification.
- SET-17 · New USDC corridor needs official support, verified deployment, failure drills and fresh receipts. Reconcile official deployment, asset, fees, fresh mint, delay and beneficiary recovery drill on one proposed direction. Fail gate on missing result.

Run `bash scripts/verify-worker.sh E08` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/C01-screen.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
