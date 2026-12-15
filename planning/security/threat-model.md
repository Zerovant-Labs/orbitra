# Defensive review · S4
Assume compromised browser input, stalled providers and stale database. Test controlled fixtures only. A trustworthy wallet confirmation screen, bounded treasury authority and functioning provider verification remain assumptions.

| Boundary | Risk | Control and negative test | Response |
|---|---|---|---|
| Wallet | wrong chain or stale signer | compare simulation and decoded bytes, change account before send | discard approval |
| API | cross-tenant access | scope every ID, deny wrong org and stale challenge | revoke and audit |
| Contract | replay and reentrant external calls | nonce guard, immutable peers and atomic updates, duplicate claims | pause new exposure |
| Circle | wrong domain, fee or mint | verify raw message, callers, nonce and delta | quarantine |
| OFT | peer change or unbacked mint | monitor DVN and backing, wrong peer fixture | disable route |
| ITS | reset, manager or flow change | pin registry, test stale ID | revoke capability |
| RPC | reorg, unavailable history | dual reads and overlapping cursor, gap fixture | rescan and hold |
| Database | tampering or outage | RLS, restricted roles, hash anchors, restore test | independent rebuild |
| Workers | duplicate job | lease, unique effect key and restart fixture | replay facts only |
| Web | injected content | strict CSP, no unsanitized HTML, hostile text fixture | withdraw asset |
| Operator | credential loss | distinct identities, no treasury key, exercise revocation | rotate and review |
| Release | dependency drift | immutable locks and artifact digest mismatch test | block promotion |
