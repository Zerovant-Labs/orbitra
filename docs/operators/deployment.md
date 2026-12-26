# Deployment runbook

Public deployment requires signed manifest checksums, separate secret mounts (`0400`), and dual independent RPC endpoints.

## Prerequisites

- Closed blockers `B01` through `B07`.
- Verified `ORBITRA_EPOCH`, `ORBITRA_SPEC_DIGEST`, and `ORBITRA_ORIGIN`.

## Public domain

The public host is `tallyrail.zerovant-labs.tech`. To serve it:

1. Point a DNS `A` record for the name at the host, and issue a TLS certificate for it in the TLS proxy.
2. Set `ORBITRA_ORIGIN=https://tallyrail.zerovant-labs.tech` for the API and web. SEP-10 and SIWE sign-in take their domain from it, and the API refuses other origins.
3. Set `NEXT_PUBLIC_SITE_URL` to the same value, rebuild the web app, then restart web and API.
4. Redirect every earlier host name to it. If `NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID` is set, add the name to that project's allowed origins.

Users sign in again: the session cookie belongs to the old host name.

## Worked example

1. Verify immutable artifact checksums with `scripts/provenance.sh`.
2. Deploy PostgreSQL 17 with forced RLS on every tenant table.
3. Enforce strict CSP (`default-src 'self'`, `object-src 'none'`, `frame-ancestors 'none'`) and `no-store` on private API routes.

## Upgrading to R4 (not yet performed on the public host)

1. Back up the database.
2. Set `ORBITRA_WEBHOOK_SECRET_KEY` for the API (`openssl rand -hex 32`) and keep it with the other secrets.
3. Apply migrations in order through `0034`. `0029` erases plaintext webhook secrets and disables those endpoints.
4. Register the disabled webhook endpoints again.
5. Relink each Sepolia beneficiary address, or its claim cannot be retried or reclaimed through the app.
6. Build the web app, then restart web, API and indexer together. Rebuilding under a running `next start` breaks the site.

The indexer reads its chain settings from `ORBITRA_SOROBAN_RPC_URL`, `ORBITRA_SEPOLIA_RPC_URL`, `ORBITRA_IRIS_URL`, `ORBITRA_VAULT_EVM`, `ORBITRA_REFERENCE_DEPOSIT_EVM`, and the `ORBITRA_LZ_*` and `ORBITRA_AXELAR_*` variables.

In `TESTNET`, run the indexer with both RPC URLs. It writes the USDC balance observations that policy checks require. Without a fresh observation, a USDC intent is denied with `BALANCE_STALE`. A newly linked account is denied until its first observation.

## Rail deadline window

`RailCctp`, `RailLayerzero` and `RailAxelar` built from the current source each refuse an intent whose deadline is more than 86,400 seconds ahead, so its replay key (518,400 ledgers) cannot expire while the intent is still valid. The window relies on `TreasuryPolicy` ending every deadline by the next UTC midnight. If that cap is ever loosened, raise the rail window and check it against the replay key lifetime in the same change. The R2.1 LayerZero and Axelar rails, which the public site uses, were deployed before this check.

## A fresh database creates its own LayerZero and Axelar treasuries

The LayerZero and Axelar defaults in `compose.yaml` and `config/testnet.manifest.json` belong to treasuries in one local database. Another database, including the public site, cannot use them. CCTP is separate: a new treasury gets the default CCTP rail, which is bound to `CAK6...`, so it needs its own rail too (`scripts/testnet/wire-cctp-rail.sh`).

1. Apply the migrations, or let the API apply them at startup. Set `ORBITRA_R3_POLICY_WASM_HASH` and `ORBITRA_R3_DEFAULT_RAILS`; without them the create flow answers 503.
2. Register the organisation and invite a second member, who proposes what the first one approves.
3. In the web app, create one treasury for LayerZero and one for Axelar. Each gets its own contract and a random epoch. Read the epoch with `epoch()` on the contract.
4. LayerZero: deploy `OrbitraTestOFT` on Sepolia (endpoint `0x6edce65403992e310a62460808c4b910d972f10f`) and `RailLayerzero` with `--treasury`, `--endpoint`, `--xlm_sac`, `--sac_token` (the `ORBLZ` SAC), `--remote_peer_b32` (the OFT, left-padded) and `--epoch`. Call `setPeer` on the OFT and `set_rails` on the treasury.
5. Axelar: run `scripts/testnet/axelar-deploy-orbax.mjs` with `ORBITRA_EPOCH` set to the treasury epoch, then deploy `RailAxelar` with that token id, salt and epoch, call `set_rails`, and move `ORBAX` to the treasury.
6. Fund the treasuries. Set every `ORBITRA_LZ_*` and `ORBITRA_AXELAR_*` variable on both the API and the indexer. Set all of them: the six Axelar registration values are accepted only together.
7. Change the asset and Sepolia token constants in `apps/web/src/client.ts` and rebuild the web app.
8. Link one Stellar address to each treasury. An address can be linked once in the whole database.
9. Activate a policy for the asset with action `TRANSFER`, then start the indexer with `ORBITRA_ORG_ID`.

One API and indexer pair serves one LayerZero rail and one Axelar token, because those settings are global.

## Expected result

Server and browser modes match and release integrity check passes before any route is enabled.

## Failure path

Any manifest drift or unreviewed critical change blocks promotion (`ORB-REQ-034`).

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
