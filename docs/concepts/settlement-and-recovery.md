# Settlement and Recovery

Orbitra pairs cross-chain settlement routes with explicit on-chain recovery
on Sepolia `OrbitraVault` + `ReferenceDeposit` so failed or unsettled CCTP
deliveries do not trap funds.

## ReferenceDeposit Recovery (Sepolia CCTP Ingress)

Transfers on `cctp-stellar-sepolia-usdc-v1` route to Sepolia `OrbitraVault`
and create a `ReferenceDeposit`. When a deposit is unsettled or failed, the
Beneficiary has two recovery paths:

- Immediate `retry`: The Beneficiary may call `retry` immediately without
  waiting for a timelock to re-attempt settlement.
- Timelocked `reclaim`: The Beneficiary may call `reclaim` once the 24-hour
  (`86400s`) timelock expires to withdraw the deposited funds.
- Mutual exclusivity: `retry` and `reclaim` are mutually exclusive once
  settled. After settlement completes, `reclaim` is blocked; after `reclaim`
  executes, `retry` and settlement are blocked.

```text
if deposit.settled == true  -> reject retry(), reject reclaim()
if caller == beneficiary    -> allow retry() immediately
if caller == beneficiary && block.timestamp >= created_at + 86400 -> allow reclaim()
```

## Settlement Semantics Across Rails

- Circle CCTP (`cctp-stellar-sepolia-usdc-v1`, `cctp-sepolia-stellar-usdc-v1`):
  Native USDC settlement across Stellar Testnet and Sepolia, enforcing
  `gross % 10 == 0` and 7->6 decimal normalization on Stellar-to-Sepolia ingress.
- LayerZero V2 OFT (`oft-stellar-sepolia-orblz-v1`): Lock-and-remote-OFT
  semantics for `ORBLZ` (`40600 -> 40161`). Arbitrary minting without locked
  backing is prohibited.
- Axelar ITS (`its-stellar-sepolia-orbax-v1`): Canonical interchain token
  transfer for `ORBAX` (`stellar-2026-q1-2 -> ethereum-sepolia`).

## Local Verification

Immediate `retry`, `86400s` `reclaim`, and mutual exclusivity once settled are
verified on frozen fixtures in `ORBITRA_MODE=LOCAL`. Live testnet deployment
requires gates G2-G4.
