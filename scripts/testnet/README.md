# Tallyrail Live Testnet Verification Harnesses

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
3. Sepolia `ReferenceDeposit` + `OrbitraVault`, from the repository root (needs `jq`).

   Once, before the first run:
   - Fund the deployer with Sepolia ETH.
   - Create the keystore with `cast wallet import orbitra-sepolia --interactive`. Put its password in a file with mode `600`.
   - Set `ORBITRA_SEPOLIA_RPC_URL`, `SEPOLIA_USDC_TOKEN` (Circle's published Sepolia USDC address), `SEPOLIA_TRANSMITTER` (below) and `SEPOLIA_DEPLOYER_ADDRESS`.
   - Set the three `SOURCE_*_B32` values. Each is `0x` plus the `contract` hex from `stellar strkey decode C...`:
     - `SOURCE_MESSENGER_B32`: Stellar CCTP Messenger (below).
     - `SOURCE_TREASURY_B32`: the Stellar treasury contract that burns (the one bound into `rail-cctp`).
     - `SOURCE_TOKEN_B32`: Stellar testnet USDC contract.

     The vault stores these values permanently. Compare them with a real Stellar testnet burn message before you deploy.

   ```bash
   source .orbitra/activate.sh
   # read-only: inputs, tests, nonce, balance, predicted addresses
   bash scripts/testnet/sepolia-verify.sh prepare
   # deploys both contracts and reads them back
   CONFIRM_LIVE_TESTNET=1 ETH_KEYSTORE_ACCOUNT=orbitra-sepolia ETH_PASSWORD=/path/to/password-file \
     bash scripts/testnet/sepolia-verify.sh broadcast
   # read-only, later: addresses from evidence/e01/testnet/sepolia-journal.jsonl
   ORBITRA_VAULT_EVM=0x... ORBITRA_REFERENCE_DEPOSIT_EVM=0x... bash scripts/testnet/sepolia-verify.sh readback
   ```

   Send no other transaction from the deployer while `broadcast` runs: the contract addresses depend on its nonce.
   If `broadcast` stops after it writes the journal, do not retry. Check each transaction in the journal on the explorer first.

A live CCTP run in both directions, with contracts deployed by these scripts and the CLI, is recorded in `evidence/e01/testnet/cctp-live.md`. `config/testnet.manifest.json` still names the earlier contracts.

## CCTP rail for a web-created treasury

A rail contract serves only the treasury named at its deployment, and so does an `OrbitraVault` (with its `ReferenceDeposit`). A treasury created in the web app cannot dispatch over CCTP until it has its own Sepolia pair, its own rail naming that pair, and holds USDC. The web rail setup copies the default pair, which dispatch refuses; use the script (Sepolia env as in step 3):

```bash
source .orbitra/activate.sh
CONFIRM_LIVE_TESTNET=1 scripts/testnet/wire-cctp-rail.sh <TREASURY_C_ADDR> <ADMIN_IDENTITY> <TREASURY_EPOCH_HEX>
```

The API and indexer read the pair from the treasury's rail config; `ORBITRA_VAULT_EVM` and `ORBITRA_REFERENCE_DEPOSIT_EVM` apply only where the chain names none. The script also prints the funding command. It clears the OFT and ITS rail slots.

## Recorded Upstream Pinned Testnet Contracts

- **Circle CCTP V2 Stellar Testnet (`domain 27`):** Messenger `CDNG7HXAPBWICI2E3AUBP3YZWZELJLYSB6F5CC7WLDTLTHVM74SLRTHP`, Transmitter `CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY`, Forwarder `CA66Q2WFBND6V4UEB7RD4SAXSVIWMD6RA4X3U32ELVFGXV5PJK4T4VSZ`
- **Circle CCTP V2 Sepolia (`domain 0`):** Messenger `0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA`, Transmitter `0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275`
- **LayerZero V2 (`EID 40600 -> 40161`):** Stellar Endpoint `CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV`, Sepolia Endpoint `0x6edce65403992e310a62460808c4b910d972f10f`
- **Axelar ITS (`stellar-2026-q1-2 -> ethereum-sepolia`):** Stellar ITS `CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP`, Gateway `CB2JYOOZPHO43R57TC5PXV22QICKIDC5NKRF62BZG2J6JYFUIQPIAYY3`
