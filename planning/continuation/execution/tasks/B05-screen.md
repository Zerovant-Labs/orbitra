# B05-screen · Expose consent, limits and proof for inbound attribution

E08 · B · C2 · 6 active hours · B05 · peer E01 on a distinct session · J06 J07

Read START_HERE.md, execution/prompts/E08.md, graph.yaml row B05-screen, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after B05-SDK. Accept after B05-SDK. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `apps/web/src/client.ts`
- `apps/web/src/ui/app-shell.tsx`
- `apps/web/src/ui/views/b05.tsx`
- `docs/ROADMAP.md`
- `tests/e08/E08-E.spec.ts`
- `evidence/r4/tasks/B05-screen.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/B05-screen/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Expose consent, limits and proof for inbound attribution. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the screen. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- SET-01 · Govern inbound USDC after attribution. Quarantine unattributed funds. Match one finalized burn nonce, forwarder mint and typed hook to one unused approved receiver. Unsolicited or two matches quarantine the balance. Replay credits zero.

Run `bash scripts/verify-worker.sh E08` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/B05-screen.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
