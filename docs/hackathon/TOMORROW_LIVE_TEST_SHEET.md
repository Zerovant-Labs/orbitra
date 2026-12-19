# Orbitra R3 Live Browser-Wallet Test Sheet (L-R3-01..L-R3-13)

Status: PENDING operator browser execution on `https://orbitra.79-137-204-191.nip.io`
Release scope: public testnet; unaudited; test assets only (DoraHacks Full Orbit deadline: `2026-12-29T20:00:00Z`).
Scope exception `SE-R3-01`: desktop browser wallets only (`Freighter`, `xBull`, `Hana`, `Albedo`, `MetaMask`, `Rabby`, `CoinbaseWallet`). Mobile pairing protocols are excluded.

## Rules & Pre-Flight

- Zero seeds, mnemonics, private keys, session cookies, or bearer tokens in chat, terminal history, git commits, or screenshots.
- Zero fabricated hashes. Record only confirmed on-chain hashes from Stellar Testnet (`64` hex chars) or Ethereum Sepolia (`0x` + `64` hex chars).
- Never modify or write inside `evidence/lead/` (historical R2.1 archive `L01..L08`).
- Run pre-flight unauthenticated smoke check first:
  ```bash
  node scripts/testnet/live-adversarial-r3.mjs evidence/r3/artifacts/live-unauth-smoke.json
  ```
- Recorder flags (`scripts/record-evidence-r3.mjs`):
  `--id`, `--status` (`PENDING|PASS|FAIL`), `--category`, `--operator`, `--provider`, `--chain`, `--wallet`, `--stellar-tx`, `--sepolia-tx`, `--role`, `--executed-at`, `--root`, `--redacted`, `--notes`.

Note: `record-evidence-r3.mjs` creates/updates `evidence/r3/L-R3-XX.json` and recomputes `evidence/r3/index.json` SHA-256 hashes. For structured objects verified strictly by `scripts/verify-evidence-r3.mjs` (`timelock` on `L-R3-01`, `asset_checks` on `L-R3-07`/`L-R3-08`, `adversarial` on `L-R3-09..L-R3-13`, and `artifacts` entries including `live-unauth-smoke.json`), populate those exact JSON fields after recording tx refs and re-run `node scripts/verify-evidence-r3.mjs`.

## Step 1 - Start First: L-R3-01 OrbitraVault 86,400s Timelock

Start this immediately on Day 1 because Ethereum Sepolia enforces a real 24-hour (`86400`s) delay.

1. Initiate the governed action on `OrbitraVault` using a live Sepolia browser wallet (`MetaMask`).
2. Save the confirmed Sepolia initiate hash immediately:
   ```bash
   node scripts/record-evidence-r3.mjs --id L-R3-01 --status PENDING --category timelock --operator "<HANDLE>" --chain ethereum-sepolia --provider MetaMask --wallet "<0x_PUBLIC_ADDRESS>" --sepolia-tx "<INITIATE_TX_HASH>" --role initiate
   ```
3. Record exact `timelock.initiated_at_utc` (`T0`). Earliest finalize time is `T0 + 86400s`.
4. After `>= 86400s` elapsed, finalize the same action via browser wallet and record:
   ```bash
   node scripts/record-evidence-r3.mjs --id L-R3-01 --status PASS --category timelock --operator "<HANDLE>" --chain ethereum-sepolia --provider MetaMask --wallet "<0x_PUBLIC_ADDRESS>" --sepolia-tx "<FINALIZE_TX_HASH>" --role finalize
   ```
5. Fill `timelock` in `evidence/r3/L-R3-01.json`:
   `{ "contract": "OrbitraVault", "contract_address": "<0x_VAULT>", "initiated_at_utc": "<ISO>", "finalized_at_utc": "<ISO>", "required_s": 86400, "elapsed_s": <FLOOR_SECONDS> }`.

## Step 2 - Live Browser-Wallet Matrix (L-R3-02..L-R3-06)

Connect via `/app/onboarding`, sign SEP-10 (Stellar) or EIP-191 (Sepolia) challenge, confirm org session, and execute one real testnet tx per wallet:

| ID | Provider | Network | Flag |
|---|---|---|---|
| `L-R3-02` | `Freighter` | `stellar-testnet` | `--stellar-tx "<64_HEX>"` |
| `L-R3-03` | `xBull` | `stellar-testnet` | `--stellar-tx "<64_HEX>"` |
| `L-R3-04` | `Hana` or `Albedo` | `stellar-testnet` | `--stellar-tx "<64_HEX>"` |
| `L-R3-05` | `MetaMask` | `ethereum-sepolia` | `--sepolia-tx "<0x_64_HEX>"` |
| `L-R3-06` | `Rabby` or `CoinbaseWallet` | `ethereum-sepolia` | `--sepolia-tx "<0x_64_HEX>"` |

Example:
```bash
node scripts/record-evidence-r3.mjs --id L-R3-02 --status PASS --category wallet --operator "<HANDLE>" --chain stellar-testnet --provider Freighter --wallet "<G_PUBLIC_ADDRESS>" --stellar-tx "<64_HEX>" --role primary
```

## Step 3 - Decimal & Dust Semantics (L-R3-07..L-R3-08)

| ID | Assets | Decimals (Stellar / Sepolia) | `dust_warning_shown` | Expected check |
|---|---|---|---|---|
| `L-R3-07` | `USDC`, `ORBLZ` | `7 / 6` | `true` | Submit real tx; confirm 7/6 dust warning renders in UI and exact asset refs recorded |
| `L-R3-08` | `ORBAX` | `6 / 6` | `false` | Submit real tx; confirm exact 6/6 parity with no dust warning shown |

Populate `asset_checks` entries with non-zero `stellar_asset_ref` and `sepolia_contract` plus `stellar_decimals`, `sepolia_decimals`, and `dust_warning_shown`.

## Step 4 - Adversarial Checks (L-R3-09..L-R3-13)

Matches the exact validator contract in `scripts/verify-evidence-r3.mjs`:

| ID | Check | Required `adversarial` evidence |
|---|---|---|
| `L-R3-09` | Auth challenge replay | `state_unchanged: true`, `http_statuses` each `401` or `403` |
| `L-R3-10` | Tampered XDR / wrong signer | `state_unchanged: true`, `http_statuses` each `400` or `403` |
| `L-R3-11` | Cross-org access attempt (2 wallet sessions) | `state_unchanged: true`, `http_statuses` each `403` or `404` |
| `L-R3-12` | `SUBMISSION_UNKNOWN` resend block | `state_unchanged: true`, `http_statuses: [502, 409]`, `error_codes` includes `"SUBMISSION_UNKNOWN"` |
| `L-R3-13` | Stale `scopeEpoch` discarded after account/network switch | `state_unchanged: true`, `scope_epoch: { "discarded": true, "incoming_stale": <N>, "active": <M> }` (`N < M`) |

## Step 5 - Optional Isolated R3 TreasuryPolicy Deploy

Only run when ready to spend testnet XLM on a separate R3 contract instance (never upgrade or overwrite historical `evidence/lead/` contracts):

1. Inspect dry-run: `bash scripts/testnet/deploy-r3-treasury.sh`
2. Verify reproducible WASM build (`cargo clean && stellar contract build --locked`), confirm `UsedDigest` exists in bytecode/interface, and verify `--admins` and `--operators` are disjoint testnet addresses with an unused `--epoch` and unique `--salt`.
3. Execute only with explicit env vars:
   `ORBITRA_STELLAR_SOURCE_ALIAS`, `ORBITRA_R3_ADMIN_G`, `ORBITRA_R3_OPERATOR_G`, `ORBITRA_R3_EPOCH_HEX`, `ORBITRA_R3_RAILS_JSON`
   then `bash scripts/testnet/deploy-r3-treasury.sh --execute`.
4. Read-only post-deploy verify (`--send=no`): `stellar contract info hash`, `active_wasm`, and `rails`.

## Step 6 - Final Verification & Pre-PR Gate

1. Validate R3 evidence bundle:
   ```bash
   node scripts/verify-evidence-r3.mjs
   ```
   Confirm exit code `0` (`13/13` records, bidirectional artifact checksums, zero secrets).
2. Confirm `git diff --name-status origin/main..HEAD -- evidence/lead` is empty.
3. Confirm `gitleaks` reports `0` leaks on `origin/main..HEAD` and staged changes.
4. Confirm zero internal planning files, zero `.orc-results/`, and zero AI attribution trailers in `git log origin/main..HEAD --format=fuller`.
5. Wait for partner website sync (`apps/web/app/theme.css` and `apps/web/app/page.tsx`) before opening/merging the final PR `integration/r3 -> main`.
