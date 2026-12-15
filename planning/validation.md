# R2.1 validation · 2026-12-15
This report separates static evidence from provider, host and product execution. Run the offline validation command in README.md and verify SHA256SUMS for the complete file set.

## Review against §13.2
| Review area | Evidence | Boundary |
|---|---|---|
| Inventory | 99 named paths and additional ADRs, event schema, fixture records and validator | Presence is distinct from final approval |
| Protocol | integrations/sources.md and route-matrix.yaml | B01–B03 remain open, no route enabled |
| Architecture | architecture/adr and ownership.yaml | B04 dependency and license closure outstanding |
| Finance | financial/transitions.yaml, invariants.yaml and worked-examples.md | Schema and integer consistency only |
| Interfaces | contracts.md, openapi.yaml, database-schema.md and sdk.md | OAS examples and static DDL, no ABI or PostgreSQL execution |
| Product UI | ux/sitemap.yaml, page-specifications.md and copy-deck.md | Browser checks planned |
| Docs | 29 named sources and ownership | Publication and code examples await implementation |
| Workers | execution/milestones.yaml and eight assignments | Recomputed dependency schedule and exclusive writes |
| Bootstrap | operations/host-bootstrap.md and multi-host-handoff.md | Bash syntax only, no remote actions |
| Verification | verification/ci-policy.md, test-matrix.yaml and live-testnet-plan.md | Decision cases only, no hosted CI or testnet execution |
| Operations | security and operations sections | No deployed services, credentials or restore result |
| Submission | submission/submission-checklist.md and demo-script.md | Founder waived B05 collection and confirmation |
| Machine consistency | planning/validate.py | Checks recorded below |
| Blockers | assumptions-and-blockers.md | G0 remains blocked |
## Reproduction limits
OpenAPI validation uses openapi-spec-validator 0.8.5 and Draft 2020-12 checks for local component examples. The validation environment supplied the Python validator from a read-only dependency cache. The PostgreSQL 17.12 initdb attempt stopped at shared-memory allocation because the sandbox denied shmget. No schema installation or migration success is claimed. The GitHub read-only lookup could not reach api.github.com, so repository existence and protection availability are unknown. Local shell blocks are syntax-checked only. No product build, test, third-party interaction beyond documentation research and availability checks, operator transaction or approval is recorded.

## Structural results
The offline pre-seal run validated the following on the review snapshot. Re-run the manifest verification after transfer.

| Check | Observed result |
|---|---|
| Required inventory | 99 named files including root mandate |
| Planning shapes | 28 catalogued data artifacts plus OpenAPI, standalone event and evidence schemas |
| REST | 48 H and 3 P operations, component examples and mandatory operation coverage |
| Financial | 36 transition definitions, positive and negative schema checks, six synthetic scenario summaries |
| SQL | 34 table declarations, mapped domain columns, RLS policies and referenced keys inspected statically |
| Coverage | 34 H, 3 P and 3 X requirements, 34 invariant IDs and 123 linked test specifications |
| Ownership | 195 unique milestone paths across eight assignments |
| Web | 28 screens, SDK references, local CTA targets and 29 public documentation paths |
| Schedule | 58 active packets, 71 nodes with gates and joins, 92 directed edges, no cycles or overlapping worker intervals |
| Routes | Four disabled directed rows, eight Stellar address checksums verified |
| CI | Nine classifier decision-table scenarios and zero push triggers in the specification |
| Host | Markdown links and fenced Bash syntax checked |

The validator checks published record shapes, positive and negative event examples, graph arithmetic and referential consistency. It cannot attest to the economic behavior of unimplemented contracts, provider uptime, hosted CI protections, package compatibility or database execution. Changes to the snapshot require rerunning validation. Do not interpret the test case count as product tests passed.

## Host A review rerun

The [Host A review](execution/host-a-g0-review.md) supersedes the initial snapshot's network and PostgreSQL access limits. The remote public repository and eleven refs were read back. A socket-only PostgreSQL 17.12 rehearsal installed the embedded DDL and exercised restricted tenant reads and write denial. Provider checks include unsigned simulation, WASM inspection and historical chain and Iris evidence. H0 and the approved release gate checks remain pending.
