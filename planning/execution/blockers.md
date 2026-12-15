# Escalation queue
The canonical register is [assumptions and blockers](../assumptions-and-blockers.md). All G0 items block release. L0 may continue planning, fixture schema work and evidence gathering. No executor receives a start signal during this stage.

| ID | Escalate to | Affected milestone | Exit |
|---|---|---|---|
| B01 | L0 + operator | G0 | Circle registry documented. Compare tagged release to current WASM and ABI, confirm remote mapping, fee floor, caller tree and attestation fixture using official non-mutating evidence. |
| B02 | L0 + LayerZero operator | G0 | Obtain primary metadata showing both testnet EIDs, endpoint and library addresses, usable DVNs, executor, direction and fee option support. Pin officially licensed OFT sources and exact ABI. Validate with no transaction. |
| B03 | L0 + Axelar operator | G0 | Verify exact trusted ethereum-sepolia entry, return hub path, WASM ABI versus client 2.1.1, token manager support and fee quote source. Capture typed fixture. |
| B04 | L0 | G0 | Close compiler and package compatibility, exact transitive license review, immutable connector, image, action and tooling pins, official RPC sample fixtures and explorer URL validation. |
| B05 | Founder + L0 | G0 | Capture DoraHacks authoritative clock, UTC and IST conversion and current submission fields. Confirm human eligibility, public contact, ownership, trust assumptions and readiness date. |
| B06 | Host A | H0 | Confirm organization write access, name availability and signed authorization for remote creation. Network lookup failed locally. No absence inferred. |
| B07 | Operator | G2–G4 | Approve deployment accounts, endpoint credentials, budgets, time windows, network epoch, archive and DNS. No live test before explicit batch permission. |
| B08 | L0 + database reviewer | E06-A | Run PostgreSQL 17 DDL in isolated temporary cluster and review schema consistency. Local initdb denied shared memory. Static checks alone cannot prove server acceptance. |

After G1 isolate late provider failures to the affected live batch, impacted integration joins and final release. Workers can continue their already released fixture work. Only a signed founder scope decision may change an H requirement. An exception never converts an unverified capability into live proof.
