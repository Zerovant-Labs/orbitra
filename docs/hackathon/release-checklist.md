# Pre-Deadline Release Checklist

Target deadline: **`2026-12-29 12:00 PM UTC-8`** (DoraHacks `stellar-hacks-full-orbit`, verified `2026-12-19` in verified official primary sources).

## Already Verified (`HISTORICAL R2.1`)

- [x] Official DoraHacks timeline and 100-pt rubric recorded in verified official primary sources.
- [x] Live R2.1 contracts and digest recorded in [config/testnet.manifest.json](../../config/testnet.manifest.json) (`specDigest: e031886a...`).
- [x] `L01`-`L08` archived in [evidence/lead/live/](../../evidence/lead/live/L01.json) and indexed in [proof-index.md](proof-index.md) (`2026-12-18T17:00:30Z`).
- [x] Sepolia L1 `FAILED` adversarial reverts recorded in `L05` (`0x65da...`, `0xe587...`).
- [x] VPS deployment live at `https://orbitra.zerovant-labs.tech` (TLS/SSL) with non-root `orbitra` systemd units, `orbitra_app` PG role (`NOSUPERUSER`, `NOBYPASSRLS`), and daily backup cron.
- [x] Scope exception `ADR-R3-04` / `SE-R3-01` updated: Stellar supports Varial (formerly Freighter), xBull, Hana, Albedo, LOBSTR, and lazy-loaded Stellar WalletConnect QR in `/app`; EVM Sepolia uses desktop EIP-6963 browser wallets without mobile EVM WalletConnect QR.

## Closed Engineering Gates (R3 Integration Wave)

- [x] Real SEP-10 XDR Ed25519 verification (`Keypair.verify` + Rust) and EIP-4361 SIWE secp256k1 recovery + OS CSPRNG nonces (`ADR-R3-01`).
- [x] Fail-closed `ORBITRA_ORIGIN` validation in `TESTNET` (`ADR-R3-03`).
- [x] Removed synthetic `derive_contract_strkey` and `XDR:*` strings; wired Soroban `CreateContractV2` isolated treasury deploy builder and verified deployment `CDSJ2VM6...` (`946e0b47...`).
- [x] Replaced hardcoded indexer lag/gap values in `health.rs` with live checkpoint telemetry.
- [x] Disabled fixture arrays and `orbitra.local.workspace.v1` `sessionStorage` leaks in `TESTNET`.
- [x] Fixed clipboard failure messages, `ORBAX` 6-decimal formatting, conditional dust checks, and zero-balance progress bar (`ADR-R3-06`).
- [x] Added PostgreSQL `0006` durable preparation leases / `pg_mutation_gate` serialization and `38/38` forced-RLS tables.
- [x] Replaced inline `apps/web/src/docs.ts` duplication with disk-backed Markdown loading (`44/44` docs, `ADR-R3-05`).
- [ ] Re-verify LayerZero V2 live testnet peers, DVN, and executor config before `W2-B` (verified official primary sources).

## Fresh Live Verification (`PENDING`)

- [ ] Finish `L-R3-01`..`L-R3-13` (partial runs archived for `L-R3-01` org `R3 Live`, `L-R3-02` `CreateContractV2` `946e0b47...`, `L-R3-08` source dispatch `79380e93...`; `86400s` timelock reclaim executed separately by partner).
- [ ] Update [proof-index.md](proof-index.md) and [submission.md](submission.md) with remaining `L-R3-*` hashes only after they succeed on-chain.
- [x] Confirm live `https://orbitra.zerovant-labs.tech` routes (`/`, `/app`, `/status`, `/integrations`, `/demo`, `/docs`) after TLS/UI cutover deploy.

## Packaging, Hygiene, and Submission Gates

- [x] Record demo video following [demo-script.md](demo-script.md) and add verified video link to [submission.md](submission.md) (`docs/assets/demo/Orbitra-Product-Demo.mp4`, `.srt`, and animated GIF preview).
- [ ] Export presentation deck from [presentation-outline.md](presentation-outline.md) with no fabricated metrics or audit badges.
- [ ] Confirm owner-approved contributor names and public contact info directly in the DoraHacks submission form.
- [ ] Run repository verification commands listed in [README.md](../../README.md) (`scripts/doctor.sh`, `scripts/check-schema.sh`, `scripts/test-db.sh`, `ORBITRA_MODE=TESTNET bash scripts/release-check.sh`, `scripts/audit-coverage.sh`, `scripts/scan-secrets.sh`).
- [ ] Verify no `.env`, secrets, private keys, or internal scratch files are staged in the public GitHub repository.
- [ ] Verify public GitHub repo visibility and license, confirm disclosures (public testnet only, unaudited, test assets only, narrowed `SE-R3-01` desktop EVM scope, no reverse OFT/ITS, `86400s` CCTP-only reclaim), and submit before `2026-12-29 12:00 PM UTC-8`.
