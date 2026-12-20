# Orbitra R3 Live Acceptance Runbook (Section 10.2: L-R3-01..L-R3-13)

Status: PENDING full operator browser-wallet matrix execution on `https://orbitra.zerovant-labs.tech` (`L-R3-01`, `L-R3-02`, `L-R3-08` partially recorded on `2026-12-20`)
Scope: public testnet; unaudited; test assets only (DoraHacks Full Orbit deadline: `2026-12-29T20:00:00Z`).
Scope exception `SE-R3-01` (narrowed): EVM Sepolia supports desktop/browser EIP-6963 wallets (`MetaMask`, `Rabby`, `Coinbase Wallet`); Stellar supports `Varial` (formerly Freighter), `xBull`, `Hana`, `Albedo`, `LOBSTR`, and lazy-loaded Stellar WalletConnect QR inside `/app`.

## Mandatory Rules

- Zero seeds, mnemonics, Stellar `S...` keys, private keys, session cookies, Bearer tokens, or DB passwords in chat, logs, git commits, or screenshots.
- Zero fabricated hashes. Use only confirmed on-chain hashes (`64` hex chars for Stellar Testnet, `0x` + `64` hex chars for Ethereum Sepolia).
- Never touch `evidence/lead/` (immutable historical R2.1 archive `L01..L08`).
- `scripts/record-evidence-r3.mjs` accepts only these 14 flags:
  `--id`, `--status` (`PENDING|PASS|FAIL`), `--category`, `--operator`, `--provider`, `--chain`, `--wallet`, `--stellar-tx`, `--sepolia-tx`, `--role`, `--executed-at`, `--root`, `--redacted`, `--notes`.
- Re-running `record-evidence-r3.mjs` preserves structured `checks` JSON in `evidence/r3/L-R3-XX.json` and recomputes `evidence/r3/index.json` SHA-256 digests. Populate each case's `checks` object per `scripts/verify-evidence-r3.mjs` before running the final validator.

## Execution Order (Start L-R3-08 First)

1. **T+0 (Start first): `L-R3-08` `OrbitraVault` 86,400s timelock**
   - Trigger a real outbound CCTP `REFERENCE_DEPOSIT` action failure on Sepolia so funds rest in `OrbitraVault`.
   - Record the failed destination tx and `PENDING` status immediately (`--role schedule`):
     ```bash
     node scripts/record-evidence-r3.mjs --id L-R3-08 --status PENDING --category timelock --operator "<HANDLE>" --chain ethereum-sepolia --provider MetaMask --wallet "<0x_ADDR>" --sepolia-tx "<FAILED_DEST_TX>" --role schedule
     ```
   - Attempt an early reclaim (`< 86400s`) and record the revert under `checks.early_reclaim_negative`.
   - Do not fake or accelerate chain time. After `>= 86400s` (both wall UTC and block timestamps), execute `retry` or `reclaim`, append `--role execute --status PASS`, and set `checks.simulated_time_warp: false`.

2. **Pre-flight unauthenticated live smoke:**
   ```bash
   node scripts/testnet/live-adversarial-r3.mjs evidence/r3/artifacts/live-unauth-smoke.json
   ```
   (Confirm `all_automated_checks_passed: true` before starting wallet flows; remove or register `live-unauth-smoke.json` in `artifacts[]` before running final `verify-evidence-r3.mjs`.)

3. **Section 10.2 Execution Matrix:**

| Order | ID | Required Live Run & `checks` Coverage |
|---|---|---|
| 2 | `L-R3-01` | Fresh Stellar register (`201`), single-use invite accept (`200`), cross-org negative (`403`/`404`), stale `scopeEpoch` rejection |
| 3 | `L-R3-02` | Isolated R3 `TreasuryPolicy` deploy (`C...` distinct from other org) + real funding tx (`post_balance_minor >= funded_amount_minor`) |
| 4 | `L-R3-03` | Browser policy `activate`, `simulate`, `approve`, `reserve`, `dispatch`, `pause` (blocks dispatch), `delegate` (distinct delegator/delegate) |
| 5 | `L-R3-04` | CCTP `stellar-testnet->ethereum-sepolia` `USDC` (`7/6`, `dust_possible: true`, `dust_probe_rejected: true`, attestation `COMPLETE`) |
| 6 | `L-R3-05` | CCTP `ethereum-sepolia->stellar-testnet` `USDC` (`7/6`, `dust_possible: true`, `dust_probe_verified: true`, attestation `COMPLETE`) |
| 7 | `L-R3-06` | LayerZero OFT `stellar-testnet->ethereum-sepolia` `ORBLZ` (`7/6`, `dust_possible: true`, `dust_probe_rejected: true`, real `lz_guid`) |
| 8 | `L-R3-07` | Axelar ITS `stellar-testnet->ethereum-sepolia` `ORBAX` (`6/6`, `dust_possible: false`, exact parity, real `its_token_id` + `axelar_message_id`) |
| 1 & 14 | `L-R3-08` | Failed destination action + real `>= 86400s` `OrbitraVault` `retry`/`reclaim` + early reclaim revert |
| 9 | `L-R3-09` | 3 Stellar (`Varial`, `xBull`, `Hana`/`Albedo`) + 2 EVM (`MetaMask`, `Rabby`/`CoinbaseWallet`) real txs + XDR tamper + replay + stale `scopeEpoch` |
| 10 | `L-R3-10` | Controlled `SUBMISSION_UNKNOWN` (`[502, 409]`), persists across reload, single reconciled tx (`duplicate_tx_count: 0`), replay `409`, cross-org `403`/`404` |
| 11 | `L-R3-11` | Bounded agent grant, planner proposal within cap executed by human, over-cap/stale/revoked rejects |
| 12 | `L-R3-12` | API/indexer restart (`gap_count: 0`), VPS PG backup/restore to temp DB, SDK parity (`>= 3` endpoints), CSV + JSON exports registered in `artifacts[]` |
| 13 | `L-R3-13` | Clean-profile HTTPS desktop (`>= 1280px`) and mobile (`<= 430px`, `horizontal_overflow: false`) walkthrough with zero console/page errors and screenshots in `artifacts[]` |

## Optional Isolated R3 TreasuryPolicy Deploy (Before L-R3-02)

`create_treasury`, `approve`, `reserve`, `void`, `activate`, `revoke`, `delegate`, `remove`, `set_pause`, and `approve_funding` fail closed (`503`) in `TESTNET` when RPC simulation or an isolated R3 `TreasuryPolicy` contract is unavailable.

1. Dry-run: `bash scripts/testnet/deploy-r3-treasury.sh`
2. Confirm reproducible WASM with `UsedDigest`, disjoint `--admins`/`--operators`, unused `--epoch`, and unique `--salt`.
3. Execute with explicit env vars: `ORBITRA_STELLAR_SOURCE_ALIAS`, `ORBITRA_R3_ADMIN_G`, `ORBITRA_R3_OPERATOR_G`, `ORBITRA_R3_EPOCH_HEX`, `ORBITRA_R3_RAILS_JSON` -> `bash scripts/testnet/deploy-r3-treasury.sh --execute`.
4. Read-only post-deploy check (`--send=no`): `stellar contract info hash`, `active_wasm`, and `rails`.

## VPS PostgreSQL Backup/Restore Rehearsal (L-R3-12)

Actual non-secret container role on the VPS is `orbitra_fixture` and active DB is `orbitra_testnet`. Never drop or overwrite `orbitra_testnet`:

```bash
docker exec orbitra-pg pg_dump -U orbitra_fixture -Fc orbitra_testnet > /tmp/orbitra_r3_backup.dump
sha256sum /tmp/orbitra_r3_backup.dump
docker exec orbitra-pg createdb -U orbitra_fixture orbitra_restore_check
docker exec -i orbitra-pg pg_restore -U orbitra_fixture -d orbitra_restore_check --no-owner < /tmp/orbitra_r3_backup.dump
# Compare row counts and ledger hash between orbitra_testnet and orbitra_restore_check, then clean up:
docker exec orbitra-pg dropdb -U orbitra_fixture orbitra_restore_check
rm -f /tmp/orbitra_r3_backup.dump
```

## Final Gate Before PR `integration/r3 -> main`

1. `node scripts/verify-evidence-r3.mjs` exits `0` (`13/13` records, bidirectional artifacts, zero secrets).
2. `git diff --name-status origin/main..HEAD -- evidence/lead` is empty.
3. `gitleaks` reports `0` leaks; zero internal plan folders, scratch outputs, `.env`, or AI trailers in git history.
4. Partner design sync decision (`ADR-R3-07`: `apps/web/app/theme.css` and `apps/web/app/page.tsx`) completed before final merge.
5. Architecture note: `crates/api/src/main.rs` serializes `persist_after_mutation` with `pg_mutation_gate` (atomic for the single-instance VPS API); multi-replica DB-first SQL transactions are deferred to post-hackathon hardening.
6. Keep public claim strictly: `public testnet; unaudited; test assets only`. Merge before `2026-12-29T20:00:00Z`.
