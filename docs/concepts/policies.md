# Policies

Orbitra enforces treasury constraints on-chain through `treasury-policy`.
Policies bound what Agents may propose under delegated Grants and require
human Admin approval of exact intent digests before execution.

## Two-Step Policy Validation

Every cross-chain treasury action passes two verification layers:

1. Delegated Grant bounds: When an Agent calls `Planner::propose`, the proposal
   must satisfy an active Grant (permitted route, asset, amount bounds,
   destination constraints, and validity window).
2. Exact digest approval: A human Admin approves the exact `BoundIntent::digest`
   on `treasury-policy`. Changing any bound field alters the digest and causes
   verification to fail.

## Route-Specific Rules

Policies enforce each rail's structural invariants before dispatch:

```text
cctp-stellar-sepolia-usdc-v1:
  - gross % 10 == 0 (7->6 decimal normalization at rest)
  - Sepolia target: OrbitraVault + ReferenceDeposit
  - Recovery: immediate retry or reclaim after 86400s

oft-stellar-sepolia-orblz-v1:
  - Endpoints: 40600 -> 40161
  - Backing: lock-and-remote-OFT; no minting without locked backing

its-stellar-sepolia-orbax-v1:
  - Endpoints: stellar-2026-q1-2 -> ethereum-sepolia
  - Transfer: canonical Axelar ITS token transfer
```

## Enforcement Boundary

Because `treasury-policy` verifies human Admin approval of `BoundIntent::digest`
on-chain, neither the backend DB nor AI agents can move funds directly or
bypass Grant limits.

Policy evaluation is verified on frozen fixtures in `ORBITRA_MODE=LOCAL`;
testnet deployment requires gates G2-G4.
