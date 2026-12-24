# Agents and authorization

Delegated agents compute deterministic target deficits and create proposals for human review.

## Prerequisites

- Active on-chain `Grant` binding one `agent` address, one `route`, one `asset`, a per-proposal `cap`, and `until` timestamp.
- Finalized balance observations no older than 60 seconds.

## Worked example

`Deficit = max(0, target - observedDestination - matchedInboundCommitted)`.
If deficit is `10000000` atomic units and within `cap`, `Planner::propose` returns an `AgentProposal` with exact quote, fee currency, and human approval requirement.

## Expected result

A human operator converts the proposal into an intent, and distinct treasury admins approve the digest in their wallets.

## Failure path

If target is already met (`deficit = 0`), observation is stale, or the grant was revoked, creation fails closed with `422 POLICY_DENIED` or `403 FORBIDDEN`.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
