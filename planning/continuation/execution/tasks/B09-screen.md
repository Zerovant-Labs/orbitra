# B09-screen · Expose consent, limits and proof for routing and SDK

E08 · B · C2 · 6 active hours · B09 · peer E01 on a distinct session · J06 J10

Read START_HERE.md, execution/prompts/E08.md, graph.yaml row B09-screen, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after B09-SDK. Accept after B09-SDK. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `apps/web/src/client.ts`
- `apps/web/src/ui/app-shell.tsx`
- `apps/web/src/ui/views/b09.tsx`
- `docs/ROADMAP.md`
- `tests/e08/E08-E.spec.ts`
- `evidence/r4/tasks/B09-screen.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/B09-screen/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Expose consent, limits and proof for routing and SDK. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the screen. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- LIQ-10 · Compare total cost/time only for equivalent asset, direction, action, finality and recovery. Compare only identical asset identity, direction, operation, finality and recovery class. Current dissimilar rails return no comparable option.
- LIQ-11 · Provider success, delay, unresolved count and recovery with window, sample size and explicit denominators. Over 30 days show submitted, delivered, action-complete, delayed, unresolved and recovered counts with explicit denominator. Pending never success.
- REL-15 · Versioned SDK methods and runnable proposal-to-verified-receipt example with typed failures. Run versioned Rust and TS proposal-to-receipt examples on clean host. Typed stale, denied and incomplete results match API.
- REL-19 · Isolated developer sandbox credentials or local fixtures, deterministic resets, no live signing. Reset isolated developer fixtures. Verify production credentials, live RPC and wallet calls are unreachable.

Run `bash scripts/verify-worker.sh E08` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/B09-screen.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
