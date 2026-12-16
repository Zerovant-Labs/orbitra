# Agents and Authorization

Orbitra lets automated planners and AI agents propose bounded cross-chain
operations without granting them approval authority or direct custody.
Neither the backend DB nor AI agents can move funds directly.

## Role Separation

| Actor | Permitted Action | Authorization Limit |
| --- | --- | --- |
| Agent (Proposer) | Calls `Planner::propose` under a delegated Grant | Cannot approve `BoundIntent::digest` or move funds |
| Human Admin | Approves exact `BoundIntent::digest` on `treasury-policy` | Required for execution of bound parameters |
| Beneficiary | Calls `retry` or `reclaim` on Sepolia `ReferenceDeposit` | Limited to unsettled/failed deposits per timelock |
| Backend DB | Indexes route status and intent metadata | Holds zero custody or signing rights |

## Delegated Grants and Planner::propose

Admins issue bounded Grants that constrain what an Agent can propose. When
preparing an operation, the Agent invokes `Planner::propose`:

```text
1. Admin issues bounded Grant -> Agent
2. Agent calls Planner::propose(...) -> creates BoundIntent + BoundIntent::digest
3. Human Admin inspects decoded fields and approves BoundIntent::digest on treasury-policy
4. On-chain execution checks exact BoundIntent::digest approval before dispatch
```

## Why BoundIntent::digest Matters

Approval on `treasury-policy` never grants open-ended spending power. The Admin
signs off on the exact `BoundIntent::digest`. If any bound parameter (route ID,
amount, destination, or recovery target) changes after proposal, the digest
mismatch blocks execution.

## Operational Guidelines

- Isolate Agent Grant keys from human Admin keys.
- Enforce route invariants (such as `gross % 10 == 0` for
  `cctp-stellar-sepolia-usdc-v1`) prior to Admin review.
- Test Grant limits and unauthorized-actor rejections in `ORBITRA_MODE=LOCAL`
  on frozen fixtures before gates G2-G4 testnet deployment.
