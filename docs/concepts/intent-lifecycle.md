# Intent Lifecycle

Every Orbitra treasury transfer follows a deterministic lifecycle from bounded
proposal to final settlement or timelocked reclaim.

## Lifecycle State Machine

```text
[Planner::propose] (Agent under Grant)
        |
        v
[Approved] (Human Admin approves BoundIntent::digest on treasury-policy)
        |
        v
[Dispatched] (CCTP / LayerZero V2 OFT / Axelar ITS)
        |
        +---> [Settled] (terminal)
        |
        +---> [ReferenceDeposit: Unsettled / Failed] (Sepolia CCTP ingress)
                    |
                    +---> retry (immediate) ----------> [Settled] (terminal)
                    |
                    +---> reclaim (after 86400s) -----> [Reclaimed] (terminal)
```

## Stage Breakdown

1. Proposed: An Agent submits a bounded intent via `Planner::propose`. Route
   preconditions (such as `gross % 10 == 0` on `cctp-stellar-sepolia-usdc-v1`)
   are validated.
2. Approved: A human Admin approves the exact `BoundIntent::digest` on
   `treasury-policy`. Without this approval, funds cannot leave custody.
3. Dispatched: The authorized source transaction executes on Stellar Testnet
   or Sepolia (`cctp-*`, `oft-*`, or `its-*`).
4. Settlement or Recovery: Sepolia CCTP ingress enters `OrbitraVault` +
   `ReferenceDeposit`. If unsettled or failed, the Beneficiary may call `retry`
   immediately or `reclaim` after the 24-hour (`86400s`) timelock expires.
   Once settled, `retry` and `reclaim` are mutually exclusive.

## Mode Verification

All state transitions run against frozen fixtures in `ORBITRA_MODE=LOCAL`.
Live Stellar Testnet <-> Ethereum Sepolia deployment requires gates G2-G4.
