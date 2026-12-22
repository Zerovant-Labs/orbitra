# B01-SDK · Bind typed client methods for admin governance

E07 · B · C2 · 6 active hours · B01 · peer E01 on a distinct session · J09

Read START_HERE.md, execution/prompts/E07.md, graph.yaml row B01-SDK, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after B01-service. Accept after B01-service. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/sdk/src/r3.rs`
- `packages/sdk/src/r3.ts`
- `tests/e07/E07-C.rs`
- `evidence/r4/tasks/B01-SDK.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/B01-SDK/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Bind typed client methods for admin governance. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the SDK. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- GOV-01 · Independent critical admin quorum distinct from payment approval. Two of three named admins sign one config digest. One admin plus a payment-only approver fails. Same human twice contributes once.
- GOV-02 · Delay loosening. Show pending diff, activation time, cancellation and veto rights. Queue loosened cap at T with 86400s delay. Deny T+86399, allow T+86400 after quorum unless vetoed. Mixed changes count as loosening.
- GOV-03 · Tighten promptly after approval. Revalidate pending work, preserve funded claims. Tighten cap after independent quorum immediately. Hold exceeding new ceiling becomes unusable. Existing funded claim retains beneficiary and balance.
- GOV-06 · Pause asset across routes. Prove others unaffected. Pause the identified USDC asset across every applicable treasury route and keep other issuers usable. Deny ticker-only selection.
- GOV-07 · Disable faulty adapter, preserve safe withdrawal or authorized recovery. Disable an adapter between funding and execute. Suppress new deposits and retry against it. Reclaim remains reachable under original vault rules.
- GOV-08 · Rotate signers preserving quorum and auditable effective versions. Revoke removed keys. Rotate one key in 2 of 3, reject a resulting 1-key set. Removed signer cannot complete old approvals or reactivate an expired proposal.
- GOV-20 · Bind upgrade to reviewed artifact, config and rehearsal. Service old liabilities. Replay accepted state before code change. Compare immutable claims and authorization. Mismatched artifact or altered permission blocks change.
- REL-08 · Rehearse historical upgrade. Compare authorization, events, balances, unresolved claims and storage. Replay previous deployed history on isolated fork, compare storage, auth decisions, balances and claim recovery. Block unexplained change.

Run `bash scripts/verify-worker.sh E07` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/B01-SDK.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
