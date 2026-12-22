# Baseline and correction ledger · 21 December 2026

Product SHA 6f522971957bb5cc578a1d0421f6bba778f0e509, origin/main matched by ls-remote. 168 commits, 21 heads, no open PRs, one checkout and no stashes at takeover. No staged or modified tracked files. Original compact untracked. Only origin/control/handoff was unmerged. Preserve handoff, remote-verification, checkouts and executor acknowledgements at 81b691eae23482d7253de134d6326a849d9ba8c2. Latest changes #36–38 repair account linking, SIWE decoding, finality polling and invite expiry. Recheck before H0.

Historical detail in source/opus/baseline-report.md is a snapshot, subject to this ledger. Recovered four audits, web inventory, register, source survey and baseline, plus 37 decisions. Subsequent five planning assignments stopped before writing. Raw drafts are evidence of analysis only. No deployment inference. See decisions/ADR-R4-001-amend-r2-mandate.md for binding corrections.

## Defects and regression contracts

|ID and owner|Inspection at base|Acceptance|
|---|---|---|
|A-FIX-01 F06|tests/e06/E06-A.rs:762 read_to_end resets on macOS. Confirmed outside sandbox. Socket denial in sandbox is separate.|Capture failing request and framing. Use fully consumed request and length-aware response assertions. Repeat isolated test three times and retain all role, CSRF, tenant and 48 operation assertions. No ignored resets.|
|A-FIX-02 F01/A31/A62|crates/api/src/intents.rs:243, rails.rs:1337–1358 rescale a source minimum after approval and overwrite digest|Compute once, cross-check Soroban bytes, provider hook and approval. Reject mismatches.|
|A-FIX-03 A62|intents.rs:599–645 substitutes grant/hash/address. storage.rs:1589–1614 distinguishes humans from grants.|Prove authorized human zero grant and delegated nonzero grant. Reject malformed hashes and simulated fallback in TESTNET.|
|A-FIX-04 F03/A62|prep_r3.rs:660–765 hashes delimited fields and length-prefixed fields differently. rail-cctp/src/prepare.rs:259 has a third domain.|Signed approval bytes equal persisted and returned digest. Explicitly distinguish independent provider message ID.|
|A-FIX-05 F02/A65/A83|OrbitraVault.sol:271–355, api/src/intents.rs:1911,2171 and recovery.tsx:133 disagree on capacity rejection and time.|Same effective claim, finalized block timestamp, actual caller and next attempt throughout.|
|A-FIX-06 A21/A66|treasury.rs:1065,1156,1194,1305,1379 and intents.rs:1816 discard failures or conflicts.|One posting primitive, atomic rollback, same key and altered content returns conflict.|
|A-FIX-07 A66/A85|reports.rs:73 and client.ts:1600,1902 can truncate exports.|Multi-page snapshot agrees by count, totals and digest with the ledger under concurrent inserts.|
|A-FIX-08 A11/A12|policy lib.rs:431–471, dispatch.rs:270–291 apply UTC and lifetime counters. Dispatch resolves rails positionally.|Bind route identity and version. Separate lifetime from unresolved. Verify pause scope and grant race.|
|EVD-FIX-01 A72/I03|scripts/verify-evidence-r3.mjs:262 trusts recorded confirmation. release-check.sh:37–38 checks older evidence.|Independent chain lookup distinguishes tamper, missing and historical. Require new release manifest binding.|
|UX-LIC-01 A84|font notice exists. status/page.tsx:15–17 seeds fixed time. Prior audit counted 35 files.|27 page entries, two fallback components, four handlers. Verify fonts, remove invented observation time, preserve unknown.|
|CI-01 F00|scripts/classify.py and .github/workflows/review.yml classify against base and test merge.|Retain C2, terminal orbitra-accept, no push workflow. Validate continuation separately.|
|SPEC-01 F00|51 frozen methods including 3 deferred webhooks. 48 implemented plus 12 R3 overlay methods, POST accounts/challenge and GET /metrics.|Compare exact registered 62 method/path pairs. Metrics stay internal. Preserve transactions endpoint already present.|

## Evidence limits

The R2.1 planning digest is 23ce53cbd203b9cd321ef7d9a2b38abd0a0dcdcb7f3e58449300739839c3a697. Runtime spec digest is e031886a57b05f289cb1cb14c5596d9c3ff36b16d4f267c2b48fc416806cd691. G0–G7 and L01–L08 cite 563cc69461721fc04ed391f0e806f5b3ff4a2f8f. Changes since then include vault initialization guards, rail replay handling, OFT, policy storage and settlement recovery. config/testnet.manifest.json remains R2.1. Read docs/hackathon/proof-index.md lines 70 onward for three partial cases. No current live proof. Fresh GETs of /, /demo and /status returned HTML. No authenticated or interactive browser result inferred.
