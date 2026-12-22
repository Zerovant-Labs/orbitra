# R4 planning review · 21 December 2026

**Planning candidate, implementation held.** Existing product base 6f522971957bb5cc578a1d0421f6bba778f0e509. The tracked continuation directory is the deliverable. Exact immutable inventory and SHA-256 per file in SHA256SUMS. Seven mutable records under execution/control/ are tracked separately. Use git ls-files planning/continuation for full inventory.

## Coverage and release order

131 unique features, A 46, B 59, C 19, R 7. 89 upstream-inspired and 42 original. Canonical baseline assessment 67 partial, 55 missing, 2 implemented but unverified, 7 research, zero current verified. The recovered count of 11 implemented was too generous. Nine entries had concrete behavior gaps and supplier verification had no supplier identity. Preserve all 40 historical requirements including exclusions, 34 invariants and prior test evidence separately. No lift in authority from a favorable status.

First usable flow is J01–J05, verified supplier and INV-1042, exact quorum, outbound CCTP reference action, failed action, beneficiary recovery, resumption and independent finance acceptance. Keep pending amounts locked. Reclaim pays destination beneficiary and never reverses source debit. J06 verifies assisted funding and directed ORBLZ and ORBAX transfers independently. J07 remains Lab until attribution, new deployment and isolated leg evidence. Check J08–10 for exception, delegation, privacy and evidence.

The recommended 3C2L configuration starts H0 then F00 after authorization. First queues F01, F03, F06 and F08. Next F02, F04, F07 and A81 after prerequisites. Active core estimate 107 h plus review and external waits. See execution/staffing.md and schedules.yaml for other mixes, risk and slack. Planning does not release worker leases.

## Critical review and residual risk

|Challenge|Disposition|
|---|---|
|Could another checkout lose Opus’s work?|Recovered ignored and temporary materials preserved in local planning commits, brief copied verbatim. Validate original R2.1 inventory separately. Remote durability pending authorization.|
|Could a valid signature refer to a different transfer?|Block release on the human grant sentinel, destination minimum, funding preimage or prepared digest mismatch. Fix through F01/F03/A62 and independently decode every wallet payload.|
|Can recovery be incorrectly blocked or paid twice?|Preserve immediate capacity rejection and exact timeout, test competing attempts. Pending response always reconciles before retry. Deployed code and current chain state still require human verification.|
|Can an invoice or balance be falsely settled?|D-060 locks payment until independent acceptance. Journal conflicts abort. Exports pin complete snapshots. Ledger, application and finance have separate truth conditions.|
|Can historic or partial proof be advertised as live?|Eight historical records and thirteen pending R3 cases remain separate from 131 proposed case claims. Three partial records have no current certification.|
|Can a returning account overwrite a successor?|Local synthetic rehearsal passed with no lost committed changes. Verify real protected refs, credentials and another host before enabling work.|
|Can a new route or privacy feature ship without evidence?|All later work requires explicit gates. Reject unsupported attribution, unknown dependencies, replay, data leakage and incomplete proof.|

Highest residual risk is divergence between prepared authority, actual chain state and projected accounting during an interrupted transaction. Reconcile the original R3-08 burn before any new related action. A proof gap cannot be solved by another payment.

## Verification record

- Product snapshot inspected with Git status, reflog, branch ancestry, remote heads and PR inventory. Prior source R2.1 artifacts retained. Four historical protocol routes. Read-only public HTML checks for home, demo and status succeeded.
- Python validation checked original 121 sealed inputs, 15 runtime spec checksums, 36 canonical transitions, OpenAPI, requirement membership, 188 packets and four schedules. Reviewed all 33 screen contracts, 138 matrix bindings and 25 proposed HTTP operations structurally. Verified 10000 remainder inputs. See validate.py for the complete automated boundary.
- Targeted existing Rust policy and settlement tests passed 21. Evidence verifier unit tests passed 5. Existing T-020 failed at tests/e06/E06-A.rs:762 with ConnectionReset on macOS. Existing R3 verification failed for missing evidence/r3/index.json. These remain product blockers.
- verification/rehearsal.json records a synthetic fresh-clone exercise. Its elapsed time measures local reproduction only. Independent audit here means a separate pass against source, checksums, mappings and tests, not external approval. No human review is claimed.
- Node installed on this host was 25.2.1 instead of 22.22.0. Forge was absent. No full web, Foundry, screen reader, wallet, database, live deployment or external certification is claimed. H0 must verify actual tools and isolation. B01–04, B07–08 and all current proof gaps remain owned in execution/control/blockers.md.

## Approval boundary

Review git rev-parse HEAD and shasum -a 256 planning/continuation/SHA256SUMS. Next approval is explicit acceptance of the R4 planning digest and ADR-R4-001, plus authorization for the named local implementation packets after their prerequisites. Technical G0 remains pending applicable blocker resolution or signed exceptions. Publication, branch protections, funded operations, deployment, live signing and mainnet remain separately gated. No approval is inferred from this document.
