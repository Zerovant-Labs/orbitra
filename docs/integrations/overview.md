# Integrations Overview

Orbitra exposes a common policy, approval, and recovery model across all
supported cross-chain rails. Integrators connect as planners, Admin signers,
recovery watchers, or read-only indexers.

## Route Manifest

```json
{
  "routes": [
    {
      "id": "cctp-stellar-sepolia-usdc-v1",
      "rail": "circle-cctp",
      "asset": "USDC",
      "target": "OrbitraVault + ReferenceDeposit",
      "invariants": ["gross % 10 == 0", "7->6 decimals", "reclaim after 86400s"]
    },
    {
      "id": "cctp-sepolia-stellar-usdc-v1",
      "rail": "circle-cctp",
      "asset": "USDC",
      "direction": "ethereum-sepolia -> stellar-testnet"
    },
    {
      "id": "oft-stellar-sepolia-orblz-v1",
      "rail": "layerzero-v2-oft",
      "asset": "ORBLZ",
      "endpoints": "40600 -> 40161",
      "semantics": "lock-and-remote-OFT"
    },
    {
      "id": "its-stellar-sepolia-orbax-v1",
      "rail": "axelar-its",
      "asset": "ORBAX",
      "endpoints": "stellar-2026-q1-2 -> ethereum-sepolia",
      "semantics": "canonical-interchain-transfer"
    }
  ]
}
```

## Integration Touchpoints

- Agent planners: Submit bounded proposals via `Planner::propose` under Grants.
- Admin approval clients: Decode intents and sign exact `BoundIntent::digest`
  approvals on `treasury-policy`.
- Settlement watchers: Monitor `OrbitraVault` and `ReferenceDeposit` events for
  immediate `retry` or `86400s` `reclaim` eligibility.
- Backend indexers: Track execution state without holding custody keys;
  neither the backend DB nor AI agents can move funds directly.

## Local Verification vs Testnet

Verify integrations with `ORBITRA_MODE=LOCAL` on frozen fixtures first. Live
testnet deployment across Stellar Testnet <-> Sepolia requires gates G2-G4.
