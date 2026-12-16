# Orbitra Overview

Orbitra is a policy-controlled, recoverable settlement layer for cross-chain
treasury operations between Stellar Testnet and Ethereum Sepolia.

## Core Architecture

Orbitra separates proposal, approval, and settlement across explicit boundaries:

- Authorization: Agents propose bounded operations under delegated Grants via
  `Planner::propose`. Human Admins approve the exact `BoundIntent::digest` on
  `treasury-policy`. Neither the backend DB nor AI agents can move funds directly.
- Recoverable ingress: Circle CCTP transfers from Stellar Testnet to Sepolia
  target `OrbitraVault` and `ReferenceDeposit`. A Beneficiary can `retry` an
  unsettled or failed `ReferenceDeposit` immediately, or `reclaim` after a
  24-hour (`86400s`) timelock expires. Both actions are mutually exclusive once settled.
- Deterministic accounting: Asset normalization and supply-backing checks run
  before cross-chain dispatch.

## Supported Routes

| Route ID | Protocol | Asset | Direction / Endpoints | Key Semantics |
| --- | --- | --- | --- | --- |
| `cctp-stellar-sepolia-usdc-v1` | Circle CCTP | USDC | Stellar Testnet -> Sepolia | 7->6 decimals (`gross % 10 == 0`); `OrbitraVault` + `ReferenceDeposit` |
| `cctp-sepolia-stellar-usdc-v1` | Circle CCTP | USDC | Sepolia -> Stellar Testnet | Reverse native USDC transfer |
| `oft-stellar-sepolia-orblz-v1` | LayerZero V2 OFT | ORBLZ | `40600 -> 40161` | Lock-and-remote-OFT; no arbitrary minting without locked backing |
| `its-stellar-sepolia-orbax-v1` | Axelar ITS | ORBAX | `stellar-2026-q1-2 -> ethereum-sepolia` | Canonical interchain token transfer |

## Verification and Deployment Modes

Orbitra separates local fixture verification from live testnet execution:

```bash
# Local verification runs deterministically against frozen fixtures
export ORBITRA_MODE=LOCAL
```

- `ORBITRA_MODE=LOCAL`: Runs verification on frozen fixtures without live
  network broadcasts or external relayers.
- Testnet deployment: Requires passing gates G2-G4 before enabling live
  Stellar Testnet <-> Ethereum Sepolia execution.

## Next Steps

- [Quickstart](./quickstart.md) for local fixture verification.
- [Testnet Setup](./testnet-setup.md) for Stellar Testnet and Sepolia readiness.
- [Settlement and Recovery](../concepts/settlement-and-recovery.md) for `ReferenceDeposit` rules.
