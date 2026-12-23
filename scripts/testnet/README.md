# Orbitra Live Testnet Verification Harnesses

Use these scripts to execute real `TESTNET` deployments, `pin_wasm`/`upgrade`/`rollback` lifecycle checks, and L1 `FAILED` adversarial proofs once funded testnet accounts and RPC endpoints are configured.

## Prerequisites

- **Stellar Testnet (`stellar:testnet`):**
  - `stellar` CLI (`30.0.1+`) with three funded Testnet key identities configured via `stellar keys`:
    - `STELLAR_ADMIN_IDENTITY` (contract deployer and policy admin)
    - `STELLAR_OPERATOR_IDENTITY` (dispatch signer)
    - `STELLAR_OUTSIDER_IDENTITY` (unprivileged signer used for L1 `FAILED` negative tests)
  - `ORBITRA_SOROBAN_RPC_URL` (default `https://soroban-testnet.stellar.org`)
- **Ethereum Sepolia (`eip155:11155111`):**
  - `forge` (`1.5.1`) and `solc` (`0.8.30`) via `.orbitra/toolchain/foundry` (or WSL on Windows)
  - `ORBITRA_SEPOLIA_RPC_URL`
  - A Foundry keystore account for the deployer (funded with Sepolia ETH for gas only; never commit keys)
- **Built Soroban WASM targets:**
  - `cargo build --release --target wasm32v1-none --locked --offline -p orbitra-treasury-policy -p orbitra-soroban-cctp -p orbitra-soroban-layerzero -p orbitra-soroban-axelar`

## Execution Order

1. Run preflight validation (no signing, no network spend):
   ```bash
   ORBITRA_MODE=TESTNET bash scripts/testnet/preflight.sh
   ```
2. Deploy `treasury-policy` on Stellar Testnet and run `pin_wasm` -> `upgrade` -> `rollback` (upgrade needs `ORBITRA_V2_WASM_HASH`, else reported BLOCKED) + L1 `FAILED` enforcement transactions:
   ```bash
   CONFIRM_LIVE_TESTNET=1 \
   STELLAR_ADMIN_IDENTITY=orb-admin \
   STELLAR_OPERATOR_IDENTITY=orb-op \
   STELLAR_OUTSIDER_IDENTITY=orb-outsider \
   bash scripts/testnet/stellar-verify.sh
   ```
3. Sepolia `ReferenceDeposit` + `OrbitraVault`. All modes need `ORBITRA_SEPOLIA_RPC_URL`, `SEPOLIA_USDC_TOKEN`, `SEPOLIA_TRANSMITTER` and `SOURCE_{MESSENGER,TREASURY,TOKEN}_B32`:
   ```bash
   # read-only: tests, nonce, predicted addresses
   SEPOLIA_DEPLOYER_ADDRESS=0x... bash scripts/testnet/sepolia-verify.sh prepare
   # signs from a Foundry keystore (cast wallet import NAME --interactive)
   CONFIRM_LIVE_TESTNET=1 SEPOLIA_DEPLOYER_ADDRESS=0x... ETH_KEYSTORE_ACCOUNT=NAME ETH_PASSWORD=/path/to/password-file \
   bash scripts/testnet/sepolia-verify.sh broadcast
   # read-only: code and mutual binding
   ORBITRA_VAULT_EVM=0x... ORBITRA_REFERENCE_DEPOSIT_EVM=0x... bash scripts/testnet/sepolia-verify.sh readback
   ```

## Recorded Upstream Pinned Testnet Contracts

- **Circle CCTP V2 Stellar Testnet (`domain 27`):** Messenger `CDNG7HXAPBWICI2E3AUBP3YZWZELJLYSB6F5CC7WLDTLTHVM74SLRTHP`, Transmitter `CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY`, Forwarder `CA66Q2WFBND6V4UEB7RD4SAXSVIWMD6RA4X3U32ELVFGXV5PJK4T4VSZ`
- **Circle CCTP V2 Sepolia (`domain 0`):** Messenger `0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA`, Transmitter `0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275`
- **LayerZero V2 (`EID 40600 -> 40161`):** Stellar Endpoint `CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV`, Sepolia Endpoint `0x6edce65403992e310a62460808c4b910d972f10f`
- **Axelar ITS (`stellar-2026-q1-2 -> ethereum-sepolia`):** Stellar ITS `CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP`, Gateway `CB2JYOOZPHO43R57TC5PXV22QICKIDC5NKRF62BZG2J6JYFUIQPIAYY3`
