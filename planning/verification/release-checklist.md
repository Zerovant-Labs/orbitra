# Release decision
Every row must name a reviewer, effective SHA, observed result, UTC and supporting hashes. Missing, stale or contradicted proof fails. All rows currently pending.

| Acceptance | Path | Reviewer |
|---|---|---|
| H trace rows pass, no unresolved critical exceptions | evidence/lead/coverage.json | L0 |
| All three live token movements and business recovery | evidence/lead/live/L01.json through L08.json | operators |
| No open P0/P1, permissions and secret checks | evidence/lead/security.json | security reviewer |
| Frozen routes, hashes and config | evidence/lead/deployment.json | Host A |
| Critical PR checks and one integrated regression | evidence/lead/G6.json | L0 |
| Cold restore and restart parity | evidence/e06/E06-C.json | operator |
| SDK examples and clean-clone proof | evidence/e07/E07-C.json | developer reviewer |
| Browser, accessibility, links, real claims and limitations | evidence/e08/E08-D.json | product reviewer |
| Apache-2.0, NOTICE, source provenance and SBOM | evidence/lead/provenance.json | owner |
| Human release and submission approval | evidence/lead/G7.json | founder |
