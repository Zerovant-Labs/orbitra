# B03-screen · Expose consent, limits and proof for risk and exposures

E08 · B · C2 · 6 active hours · B03 · peer E01 on a distinct session · J02 J08

Read START_HERE.md, execution/prompts/E08.md, graph.yaml row B03-screen, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after B03-SDK. Accept after B03-SDK. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `apps/web/src/client.ts`
- `apps/web/src/ui/app-shell.tsx`
- `apps/web/src/ui/views/b03.tsx`
- `docs/ROADMAP.md`
- `tests/e08/E08-E.spec.ts`
- `evidence/r4/tasks/B03-screen.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/B03-screen/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Expose consent, limits and proof for risk and exposures. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the screen. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- RISK-02 · Cap outstanding per route. Unresolved dispatch retains consumption. With 22000 outstanding and 30000 cap, deny 9000. Lost response retains usage until proven resolution.
- RISK-03 · Aggregate network exposure across providers without duplication. Two providers share a network. Aggregate unique intent exposure once per network. Duplicate receipt does not reduce it twice.
- RISK-04 · Provider ceiling across routes. Show exact limiting constraint. One provider across routes has 99 of 100 consumed. Deny 2 and return provider ID, used, requested and limit.
- RISK-05 · Bound supplier/counterparty exposure across outstanding invoices. Two open invoices for one supplier share exposure. A disputed allocation cannot free room for a duplicate supplier alias.
- RISK-07 · Set oracle age, source minimum and disagreement tolerance. Block dependent decisions if unknown. Require two independent sources, age at most 60s and spread at most 50 bps of lower positive price. Fail stale, correlated and divergent pairs.
- RISK-08 · Detect stablecoin deviation. Record response and test false-alarm recovery. At 100 bps deviation hold dependent proposals. Three consecutive 30s samples within 50 bps plus operator acknowledgement allow reevaluation.
- RISK-13 · Check external signed verdict scope, issuer, expiry and replay. Never override policy. Replay a signed allow on another actor or quote. Reject expired, revoked and untrusted issuers. A valid verdict cannot override local denial.
- RISK-15 · Define breaker trip/reset, hysteresis, cooldown and audited manual override. Three consecutive failed probes trip breaker. Require 5 minutes quiet, three good probes and recorded admin reset. Never suppress observation.

Run `bash scripts/verify-worker.sh E08` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/B03-screen.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
