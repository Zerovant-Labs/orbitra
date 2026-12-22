# B04-service · Persist and enforce mandated orders

E06 · B · C2 · 6 active hours · B04 · peer E01 on a distinct session · J09

Read START_HERE.md, execution/prompts/E06.md, graph.yaml row B04-service, architecture/interfaces.md, architecture/financial.md, decisions D-060–069 and the named journeys. Start after T-AGT02, T-AGT03, T-AGT05, T-AGT06, T-AGT08, T-AGT12, T-AGT13. Accept after T-AGT02, T-AGT03, T-AGT05, T-AGT06, T-AGT08, T-AGT12, T-AGT13. Resolve each prerequisite to a reviewed SHA in integration.yaml. Missing lease, changed digest or unsigned boundary means stop. Never infer approval from this file.

## Exclusive diff

- `crates/api/src/b04.rs`
- `crates/api/src/main.rs`
- `crates/api/src/pg.rs`
- `migrations/0017_r4_b04.sql`
- `tests/e06/E06-D.rs`
- `evidence/r4/tasks/B04-service.json`

Only those paths and the assigned generation checkpoint. Read other dependencies without edits. Branch `work/B04-service/g<generation>` from the leased base. No deploy, signing, remote writes or scope changes implied.

## Work and proof

1. Reproduce the current gap using the named vectors, compare authority and fixtures, then checkpoint actual initial result.
2. Persist and enforce mandated orders. Apply the relevant object rights, error and transaction rules in architecture and product. Retain old readers and document migration impact in the evidence.
3. Replay all group cases through the service. Compare exact rule, authoritative event, amount and blocked state to each T packet. Reject unavailable prerequisites.

- AGT-02 · Show and enforce per-agent rolling spend and remaining allowance before submit. Window cap 1000 with 990 committed leaves 10. Reject 11. Released unused holds restore room, unresolved dispatch remains consumed.
- AGT-03 · Restrict merchants, assets, networks and actions. Reject unlisted recipient variant. Vary merchant alias, contract, chain and action separately. Reject unverified aliases and grants for the wrong asset.
- AGT-05 · Bind one purchase to digest, cost ceiling and expiry. Reject reuse. Bind one order digest, maximum total debit and expiration. Consume once. Replay or a one-atom increase fails.
- AGT-06 · Bind allow/hold/block to actor and intent. Reject forged/mismatched responses. Bind allow/hold/block to actor, rule revision and exact intent. Substituted actor, unsigned response or missing decision fails closed.
- AGT-08 · Shared department budget across human and automated spending. Human reserves last 20 of department limit. Agent for that department cannot consume the same amount concurrently.
- AGT-12 · Preauthorized defense only. No arbitrary transfers, redirects or self-grants. Permit only preauthorized route freeze for named trigger and TTL. Reject arbitrary payout, unpause or changing own mandate.
- AGT-13 · Authenticate machine sequence, epoch and full order terms. Deduplicate delivery. Accept next sequence in signed epoch only. Duplicate returns prior result. Gap, old epoch or changed destination is rejected.

Run `bash scripts/verify-worker.sh E06` in the isolated host environment plus the named cases. Record exact commands, reason codes, expected and actual evidence, unavailable suites and any human step in `evidence/r4/tasks/B04-service.json`. An unavailable prerequisite leaves its check open. No live calls in routine CI.

Checkpoint after changes and before handoff using execution/prompts/successor.md. Request separate reproduction and the affected C2 checks on the final candidate. Roll back by disabling the new capability, retaining data, prior readers, outstanding holds and claims. Never replay an ambiguous transaction. Return to L0 for integration/r4 acceptance.
