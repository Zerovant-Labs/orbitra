# Pre-Deadline Release Checklist

Target deadline: **`2026-12-29 12:00 PM UTC-8`** (DoraHacks `stellar-hacks-full-orbit`, verified `2026-12-19` in [planning/r3/source-register.md](../../planning/r3/source-register.md)).

## Already Verified (`HISTORICAL R2.1`)

- [x] Official DoraHacks timeline and 100-pt rubric recorded in [source-register.md](../../planning/r3/source-register.md).
- [x] Live R2.1 contracts and digest recorded in [config/testnet.manifest.json](../../config/testnet.manifest.json) (`specDigest: e031886a...`).
- [x] `L01`-`L08` archived in [evidence/lead/live/](../../evidence/lead/live/L01.json) and indexed in [proof-index.md](proof-index.md) (`2026-12-18T17:00:30Z`).
- [x] Sepolia L1 `FAILED` adversarial reverts recorded in `L05` (`0x65da...`, `0xe587...`).
- [x] VPS deployment live at `https://orbitra.79-137-204-191.nip.io` with non-root `orbitra` systemd units, `orbitra_app` PG role (`NOSUPERUSER`, `NOBYPASSRLS`), and daily backup cron ([BASELINE.md](../../planning/r3/BASELINE.md)).
- [x] Scope exception `ADR-R3-04` documented (no WalletConnect / mobile QR without Reown `projectId`).

## Open Engineering Gates (`integration/r3`, from `BASELINE.md`)

- [ ] Wire real SEP-10 XDR Ed25519 verification and EIP-4361 SIWE secp256k1 recovery; replace `RandomState` in `auth.rs:430` with OS CSPRNG (`ADR-R3-01`).
- [ ] Fail closed when `ORBITRA_ORIGIN` is missing or `localhost` in `TESTNET` (`auth.rs:350`, `ADR-R3-03`).
- [ ] Remove synthetic `derive_contract_strkey` and `XDR:*` strings in `treasury.rs`; decide/execute `ADR-R3-02` dedicated per-treasury contracts and redeploy Soroban rail `UsedDigest` bytecode if included in R3 manifest epoch.
- [ ] Replace hardcoded `indexer_lag_secs: 0` and `cursor_gap_detected: false` in `health.rs:169,172` with real checkpoint lag or degraded status.
- [ ] Clear fixture arrays and disable `orbitra.local.workspace.v1` `sessionStorage` read/write in `TESTNET` (`client.ts:1066-1235,1417-1435`).
- [ ] Fix `controls.tsx` clipboard failure message, `ORBAX` 6-decimal formatting, conditional dust check, and zero-balance progress bar (`ADR-R3-06`).
- [ ] Fix `persist_after_mutation` ordering (PG write before in-memory commit).
- [ ] Replace 2,279-line inline `apps/web/src/docs.ts` duplication with sanitized Markdown rendering from `docs/` (`ADR-R3-05`).
- [ ] Re-verify LayerZero V2 live testnet peers, DVN, and executor config before `W2-B` ([source-register.md](../../planning/r3/source-register.md)).

## Fresh Live Verification (`PENDING`)

- [ ] Execute and archive `L-R3-01`..`L-R3-13` (including `L-R3-09` individual browser wallet signing with `@creit.tech/stellar-wallets-kit` `2.8.0`).
- [ ] Update [proof-index.md](proof-index.md) and [submission.md](submission.md) with real `L-R3-*` hashes only after they succeed on-chain.
- [ ] Confirm live `https://orbitra.79-137-204-191.nip.io` routes (`/`, `/app`, `/status`, `/integrations`, `/demo`, `/docs`) after final deploy.

## Packaging, Hygiene, and Submission Gates

- [ ] Record demo video following [demo-script.md](demo-script.md) and add verified video link to [submission.md](submission.md).
- [ ] Export presentation deck from [presentation-outline.md](presentation-outline.md) with no fabricated metrics or audit badges.
- [ ] Confirm owner-approved contributor names and public contact info directly in the DoraHacks submission form.
- [ ] Run repository verification commands listed in [README.md](../../README.md) (`scripts/doctor.sh`, `scripts/check-schema.sh`, `scripts/test-db.sh`, `ORBITRA_MODE=TESTNET bash scripts/release-check.sh`, `scripts/audit-coverage.sh`, `scripts/scan-secrets.sh`).
- [ ] Verify no `.env`, secrets, private keys, or internal planning/AI scratch files are staged in the public GitHub repository.
- [ ] Verify public GitHub repo visibility and license, confirm disclosures (public testnet only, unaudited, test assets only, WalletConnect exception, no reverse OFT/ITS, `86400s` CCTP-only reclaim), and submit before `2026-12-29 12:00 PM UTC-8`.
