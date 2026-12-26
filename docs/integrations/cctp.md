# Circle CCTP V2

Circle CCTP V2 moves test USDC between Stellar Testnet (domain `27`) and Ethereum Sepolia (domain `0`) with Standard finality (`>= 2000`). Both directed USDC routes (`cctp-stellar-sepolia-usdc-v1` and `cctp-sepolia-stellar-usdc-v1`) are live-verified on Stellar Testnet and Ethereum Sepolia.

## Prerequisites

- Verified Stellar CCTP V2 contracts: Messenger `CDNG7HXAPBWICI2E3AUBP3YZWZELJLYSB6F5CC7WLDTLTHVM74SLRTHP`, Transmitter `CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY`, Forwarder `CA66Q2WFBND6V4UEB7RD4SAXSVIWMD6RA4X3U32ELVFGXV5PJK4T4VSZ`.
- Verified Sepolia CCTP V2 contracts: Messenger `0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA`, Transmitter `0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275`.
- Deployed Tallyrail CCTP contracts: Soroban `TreasuryPolicy` `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`, Soroban `RailCctp` `CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T`, Sepolia `OrbitraVault` `0x1324eE360C5e0B18fc793DE9712F3266447Da7BA`, Sepolia `ReferenceDeposit` `0x2A4951dec50691aCe423b828eDeA7bb190838F7d`.
- Temporary single-ledger SAC allowance granted to the pinned messenger and verified back to zero after burn.

## Worked example

Outbound (`cctp-stellar-sepolia-usdc-v1`, `TRANSFER_AND_ACTION`, `7 -> 6`, min `10`, max `20000000`): `TreasuryPolicy` routes through `RailCctp` calling `deposit_for_burn_with_hook` with the 92-byte `ORB1` hook targeting `OrbitraVault` (`0x1324eE360C5e0B18fc793DE9712F3266447Da7BA`) and downstream `ReferenceDeposit` (`0x2A4951dec50691aCe423b828eDeA7bb190838F7d`).
Inbound (`cctp-sepolia-stellar-usdc-v1`, `TRANSFER`, `6 -> 7`, min `1`, max `3000000`): `mint_and_forward` delivers test USDC from Sepolia directly to the Stellar `TreasuryPolicy` C-address `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`.

## Per-treasury vault and rail

`OrbitraVault.sourceTreasury` is immutable, so each treasury needs its own `OrbitraVault`, `ReferenceDeposit` and `RailCctp` ([script](../../scripts/testnet/README.md#cctp-rail-for-a-web-created-treasury)). The API and indexer read the pair from the treasury's rail config. The transfer page offers the Sepolia mint and deposit, and `Mint on Stellar` for inbound; results are in the [web verification record](../testing/web-verification.md).

## Expected result

`OrbitraVault.receiveCctp` verifies header/body versions, domain `27 -> 0`, `amount - feeExecuted >= minimum`, and token balance delta before creating a claim.

## Failure path

Preflight rejects wrong forwarder callers, stale fee quotes, or 7th-digit dust without burning USDC. On Sepolia, non-endpoint callers and replay attempts revert on L1 (`L05`, paired with simulation checks), and over-capacity `ReferenceDeposit` rejections preserve exact single-beneficiary reclaim (`L04`).

A live `REFERENCE_DEPOSIT` pays only a Sepolia wallet linked to the organization by SIWE. The API checks this at quote, intent, approval, reservation and dispatch, never on a funded claim.

Replaying an inbound `mint_and_forward` is refused by the Stellar `MessageTransmitter`, not the forwarder: error `6908` (`NonceAlreadyUsed`). Verified read-only on 2026-12-26 by simulating the attested message of testnet mint [`8156acc6...`](https://stellar.expert/explorer/testnet/tx/8156acc6f7af8a36c8677ea6b8c52f63b63d68635f0e6630ab5128e055861e0b) again (`--send=no`); `is_nonce_used` returned `true` for its nonce and `false` for an unused one.

## Related evidence

Live testnet proofs `L01`-`L05` verify deployed contract readbacks, CCTP USDC attestation and credit, `ReferenceDeposit` execution, over-capacity reclaim, and negative L1 revert plus simulation checks. See `docs/reference/release-evidence.md` and `config/testnet.r2.1.manifest.json`.
