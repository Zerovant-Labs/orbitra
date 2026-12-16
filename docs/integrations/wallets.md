# Wallet Integrations

Orbitra operates across Stellar Testnet and Ethereum Sepolia, so wallet
signing flows are separated by role and network. Human Admins and
Beneficiaries sign with wallets; neither the backend DB nor AI agents can
move funds directly.

## Signer Matrix

| Chain | Role | Signer | On-Chain Action |
| --- | --- | --- | --- |
| Stellar Testnet | Human Admin | Stellar wallet or CLI/hardware signer | Approve exact `BoundIntent::digest` on `treasury-policy` |
| Stellar Testnet | Agent (Delegated) | Scoped Grant proposer key | Call `Planner::propose` within Grant bounds |
| Ethereum Sepolia | Beneficiary | EIP-1193 Sepolia wallet (such as MetaMask) | Call `retry` or `reclaim` on `ReferenceDeposit` |

## Signing Prompt Guidelines

Before a human Admin approves `BoundIntent::digest` on `treasury-policy`,
wallet UIs should display the exact bound parameters:

```json
{
  "route_id": "cctp-stellar-sepolia-usdc-v1",
  "asset": "USDC",
  "gross_amount_7dec": "100000000",
  "precision_rule": "gross % 10 == 0",
  "sepolia_target": "OrbitraVault + ReferenceDeposit",
  "reclaim_timelock_sec": 86400,
  "bound_intent_digest": "<digest-approved-on-treasury-policy>"
}
```

Wallet integrations should enforce these client-side guards:

- Decimal check: Block `cctp-stellar-sepolia-usdc-v1` proposals where
  `gross % 10 != 0` before prompting for a signature.
- Recovery controls: Enable `retry` immediately and `reclaim` only after
  `86400s` on unsettled or failed `ReferenceDeposit` items; disable both once
  settled because they are mutually exclusive.
- Mode visibility: Show clearly whether the client is running against frozen
  fixtures (`ORBITRA_MODE=LOCAL`) or live testnets after gates G2-G4 pass.
