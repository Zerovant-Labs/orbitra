# B07-screen · Expose consent, limits and proof for evidence and access

E08 · B · C2 · 6 active hours · B07 · peer E01 on a distinct session · J08 J10

Read START_HERE.md, execution/prompts/E08.md, graph.yaml row B07-screen, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after B07-SDK. Accept after B07-SDK. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `apps/web/src/client.ts`
- `apps/web/src/ui/app-shell.tsx`
- `apps/web/src/ui/views/b07.tsx`
- `docs/ROADMAP.md`
- `tests/e08/E08-E.spec.ts`
- `evidence/r4/tasks/B07-screen.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/B07-screen/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Expose consent, limits and proof for evidence and access. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the screen. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- EVD-04 · Register sources, signing identities, field mappings, validity and revocation history. Revoke source key at time T. Reject new verdicts after T and flag earlier contested evidence for human review without deleting it.
- EVD-05 · Threshold of distinct eligible attestors. Identify correlated operators, reject duplicate weight. Two keys controlled by one operator contribute one vote. Require two independent eligible operators over the same evidence digest.
- EVD-06 · Consume stable external payment ID once across provider versions. Test concurrency. Same stable payment via two provider versions concurrently creates one consumption row. Conflicting amount triggers dispute.
- EVD-07 · Bind evidence rule version to obligation. Define revocation/dispute handling. Pin rule revision at obligation creation. New rule does not rewrite acceptance. Later revocation opens review before further credit.
- EVD-08 · Disclose selected fields. Explain independently verifiable claims. Select status only. Verify disclosed signature and provenance while hidden values remain unverified. No private field in payload or logs.
- EVD-12 · Scoped expiring auditor access with logs and revocation. Explain irreversible downloads. Limit auditor to named objects and expiry. Revoke before second read, log refusal, disclose that existing copies remain.

Run `bash scripts/verify-worker.sh E08` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/B07-screen.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
