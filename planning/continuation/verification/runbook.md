# Acceptance and reproducibility

## Clean review

Use operations/runbook.md on the exact approved head. Run python3 planning/continuation/validate.py with scripts/requirements.txt installed. Run python3 planning/continuation/verification/rehearse.py for a synthetic local takeover. Run python3 scripts/validate-spec.py and shasum -a 256 -c spec/SHA256SUMS for the baseline. Existing fixture tests are node --test tests/e08/verify-evidence-r3.test.mjs tests/e08/verify-evidence-r3-alias.test.mjs and cargo test --locked -p orbitra-treasury-policy -p orbitra-settlement. Run node scripts/verify-evidence-r3.mjs separately. Missing index must fail. Never synthesize a passing index.

Each V- case under scenarios/cases.yaml inherits initial state from its journey and owner task. Use exact error domain and rule. Fail any negative case whose only evidence is a network error. Require positive and negative checks of historical INV-001…034 against planning/verification/test-matrix.yaml. Each result includes case, run ID, environment and epoch, approved source revision, build and spec digests, manifest and config digests, actor scope, expected result, observed result, reason code, timestamp, sanitized references, command, reviewer and limitations. Store records at the packet evidence paths. Hash original bytes and preserve immutable private originals outside the public repo. Classify fixture, simulation, local_integration, historical_testnet, current_partial, current_testnet_verified, failed, blocked or unknown. No earlier class silently promotes to current verification.

## Receipt test after E07 release

Construct orbitra.receipt/1 from canonical intent payload, policy and approval references, build provenance, deployment hashes, obligation commitment, source event, provider nonce/GUID/ITS identity, destination receipt and ordered events, per-token pre/post deltas, gas payer and fees, leg outcomes, attempt records, claim beneficiary, eligibility time and journal cutoff. Use RFC 8785 canonical JSON with string amounts and SHA-256 digest. Keep originals and event proofs available to authorized reviewer. A checksum alone proves no authority. Release public projection only with specific consent, random token and expiry. Never include private commitments in public shares.

~~~bash
cargo run --locked -p orbitra-sdk --bin orbitra-verify -- offline "$BUNDLE"
cargo run --locked -p orbitra-sdk --bin orbitra-verify -- recheck "$BUNDLE" --manifest "$MANIFEST"
~~~

These commands describe future tools. Offline validates versions, commitment bytes, evidence integrity, signature references and conservation, returning INTEGRITY_ONLY. Fresh mode independently queries configured allowlisted RPCs using a second provider when available, verifies network epoch, source code, authoritative event positions, finality, token delta and journal consistency. VERIFIED only for established scope. Return exit 0 for the requested successful mode, 2 for invalid or conflicting evidence, 3 for missing/stale/unavailable proof, 4 for unsupported schema. Remove each evidence component, change one amount/payee, replay event, substitute manifest and turn RPC off. Verify offline never returns current finality. Compare exported totals across at least three pages. Public projection alone cannot prove hidden facts.

## Testnet and release

Inherit planning/verification/live-testnet-plan.md safety limits and operator stop rules. Use the lesser of any signed ceiling, active route limit or that plan. Proposed testnet amounts only. Prepare fresh quotes and explicit approvals before each batch. Track full matrix claims.yaml, including all pending R3 cases. Preserve the already reported 2 USDC source burn. Inspect authoritative nonce and destination state before any further work. Do not burn again to finish the same case.

1. Verify deployed artifacts, wallet authority and denial with no debit. Simulate 1 USDC outbound within caps and verify exact received principal and reference credit. Use separate assisted inbound up to 3 USDC only when authorized. Observe at most 90 minutes before escalation. Keep monitoring original IDs.
2. Prove a distinct controlled capacity rejection and immediate reclaim. Prove generic funded timeout independently, using finalized timestamp at 86399 and 86400. A successful early-reclaim denial cannot follow a capacity rejection. Wait the real 24h plus finality when needed. Never advance a live clock.
3. Verify directed 0.1000000 ORBLZ lock and 0.100000 remote mint, 1.000000 ORBAX burn and remote mint. Require verified peer or manager. No substitute GMP receipt. Block on reset, fee change, wrong decimals, RPC discrepancy or unavailable proof.
4. Run J01–10, with J07 Lab until gated. Check browser widths 360,390,768,1024,1440, real screen reader, keyboard, mobile wallet handoff, denied access, stale proof, disconnect, double-click and service restart. Capture sanitized user-visible result and independent event for each enabled control.
5. Batch targeted C2 checks on the final reviewed merge revision. Reproduce backup and restore, classify proof gaps, verify links and disclosures, obtain external review and signed G7 authorization. Post-G7 run five independent walkthroughs including two failures. Record funds owner, action status, remainder, next step and errors without identities. Require at least four correct and zero false completions before expansion.

## Release checklist

Reject release for missing authority, unmatched contract hash, financial discrepancy, unresolved duplicate risk, altered candidate, missing enabled proof, failed applicable CI, unverified backup recovery, incomplete critical browser journey or absent human authorization. Any narrower demo needs written owner exception and explicit disabled claims. Reopen on material changes. Preserve legacy claim servicing. Mainnet, legal acceptance and customer data require separate reviews. No routine workflow signs or spends.
