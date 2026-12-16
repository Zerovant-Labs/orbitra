# Testnet Setup

Orbitra operates between Stellar Testnet and Ethereum Sepolia. Local
verification runs on frozen fixtures (`ORBITRA_MODE=LOCAL`); deploying to live
testnets requires passing gates G2-G4.

## Prerequisites

Once gates G2-G4 are met, prepare the following before live testnet use:

- Stellar Testnet: Funded account with XLM for Soroban fees, plus required
  asset setup for USDC, `ORBLZ`, or `ORBAX` depending on active routes.
- Ethereum Sepolia: Sepolia ETH for `OrbitraVault` and `ReferenceDeposit`
  calls (`retry` and `reclaim`) plus destination execution gas.
- Key separation: Distinct signers for delegated Agent Grants (`Planner::propose`),
  human Admins (`treasury-policy`), and Sepolia Beneficiaries.

## Environment Boundaries

Keep local fixture runs strictly separated from live testnet configuration:

```text
# Local verification mode (frozen fixtures, no live chain state)
ORBITRA_MODE=LOCAL

# Testnet deployment gate requirement
GATES_REQUIRED=G2,G3,G4
STELLAR_NETWORK=testnet
EVM_NETWORK=sepolia
```

## Route Endpoints

| Protocol | Route ID | Source | Destination |
| --- | --- | --- | --- |
| Circle CCTP | `cctp-stellar-sepolia-usdc-v1` | Stellar Testnet | Sepolia (`OrbitraVault`) |
| Circle CCTP | `cctp-sepolia-stellar-usdc-v1` | Ethereum Sepolia | Stellar Testnet |
| LayerZero V2 OFT | `oft-stellar-sepolia-orblz-v1` | EID `40600` | EID `40161` |
| Axelar ITS | `its-stellar-sepolia-orbax-v1` | `stellar-2026-q1-2` | `ethereum-sepolia` |

## Pre-Flight Checklist

1. Verify all `ORBITRA_MODE=LOCAL` fixture checks pass.
2. Confirm gates G2-G4 are complete before live deployment.
3. Verify human Admin keys on `treasury-policy` are isolated from Agent Grant
   keys and backend database credentials.
4. Confirm the Sepolia `ReferenceDeposit` Beneficiary address and `86400s`
   timelock expectations before sending `cctp-stellar-sepolia-usdc-v1` traffic.
