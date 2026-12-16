# Quickstart

This guide covers local verification of Orbitra routes, policy checks, and
recovery paths. Local verification runs on frozen fixtures (`ORBITRA_MODE=LOCAL`)
and does not submit live transactions to Stellar Testnet or Ethereum Sepolia.

## 1. Enable Local Fixture Mode

Set `ORBITRA_MODE=LOCAL` before running local verification:

```bash
export ORBITRA_MODE=LOCAL
```

In `ORBITRA_MODE=LOCAL`, route validation, Admin digest approvals, and
settlement states run deterministically against frozen fixtures.

## 2. Check Route Input Constraints

On `cctp-stellar-sepolia-usdc-v1`, Stellar USDC has 7 decimals while Sepolia
USDC has 6 decimals. Orbitra enforces `gross % 10 == 0` so 7->6 normalization
drops no sub-micro fractional precision:

```text
route_id:   cctp-stellar-sepolia-usdc-v1
gross_7dec: 100000000   # 10.0000000 USDC (valid: 100000000 % 10 == 0)
net_6dec:   10000000    # 10.000000  USDC at rest on Sepolia
```

Any amount where `gross % 10 != 0` (for example, `100000005`) is rejected.

## 3. Trace Proposal, Approval, and Recovery

Across frozen fixtures, inspect each boundary in sequence:

1. Proposal: An Agent calls `Planner::propose` under a delegated Grant.
2. Approval: A human Admin approves the exact `BoundIntent::digest` on `treasury-policy`.
3. Settlement: Sepolia CCTP deposits arrive in `OrbitraVault` + `ReferenceDeposit`.
4. Recovery: For unsettled or failed `ReferenceDeposit` fixtures, the
   Beneficiary tests immediate `retry` or timelocked `reclaim` (`86400s`).
   Once settled, `retry` and `reclaim` are mutually exclusive.

## Moving to Testnet

Live Stellar Testnet <-> Ethereum Sepolia deployment requires gates G2-G4.
See [Testnet Setup](./testnet-setup.md) for testnet prerequisites.
