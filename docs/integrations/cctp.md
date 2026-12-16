# Circle CCTP V2

Circle CCTP V2 moves test USDC between Stellar Testnet (domain `27`) and Ethereum Sepolia (domain `0`) with Standard finality (`>= 2000`).

## Prerequisites

- Verified Stellar messenger `CDNG7HXAPBWICI2E3AUBP3YZWZELJLYSB6F5CC7WLDTLTHVM74SLRTHP` and Sepolia transmitter `0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275`.
- Temporary single-ledger SAC allowance granted to the pinned messenger and verified back to zero after burn.

## Worked example

Outbound `deposit_for_burn_with_hook` passes the 92-byte `ORB1` hook targeting `OrbitraVault`.
Inbound `mint_and_forward` delivers test USDC from Sepolia EOA directly to the Stellar treasury C-address.

## Expected result

`OrbitraVault.receiveCctp` verifies header/body versions, domain `27 -> 0`, `amount - feeExecuted >= minimum`, and token balance delta before creating a claim.

## Failure path

Preflight rejects wrong forwarder callers, stale fee quotes, or 7th-digit dust without burning USDC.

## Related evidence

No published testnet proof yet. External Circle Iris sandbox and explorer links are omitted in local mode (Blocker B01).
