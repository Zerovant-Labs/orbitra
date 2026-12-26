# LayerZero OFT V2

LayerZero OFT V2 moves test `ORBLZ` from Stellar Testnet (EID `40600`) to Ethereum Sepolia (EID `40161`) on route `oft-stellar-sepolia-orblz-v1` (`TRANSFER`, `7 -> 6`, min `10`, max `10000000`, `LIVE_VERIFIED`).

## Prerequisites

- Verified LayerZero V2 endpoints: Stellar Testnet `CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV` and Ethereum Sepolia `0x6edce65403992e310a62460808c4b910d972f10f`.
- Shared Soroban `TreasuryPolicy` `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ` upgraded and bound to `RailLayerzero` (`pin_wasm` `3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f`, `upgrade` `f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2`, `set_rails` `e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2`).
- Deployed Tallyrail LayerZero contracts: Soroban `RailLayerzero` `CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR`, Stellar `ORBLZ` SAC `CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO`, and Sepolia `OrbitraTestOFT` `0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342`.
- Default destination execution gas configured to `DEFAULT_LZ_RECEIVE_GAS=800_000`.

The manifest and the web app now name the 2026-12-26 UTC set: treasury `CBZO4NGZJA5UCWCT54KL5MFQLGJR5PMGH3CVJA3UFOWBUG3OAV2MC7EB`, `RailLayerzero` `CAOU3L5KR4BTPABLNMVFGTH74XUTC6LCYXILITFIE3WPW5KBZ2PETA2K`, `ORBLZ` SAC `CBVS44AT2ZSSGX473ZEHP3SOFU6DC7ISWRNP2J7MT3MRY5ZJ7XZXY5KO` and Sepolia `OrbitraTestOFT` `0x50B497Eb474bF1989DF9bd0f0EBA6208B8E2D350` (see [contract addresses](../reference/contract-addresses.md)). The addresses on this page are the R2.1 set that `L06` and the public site use. The R2.1 rail has no replay guard of its own; its treasury refuses a second dispatch.

The app's rail keeps its own replay key per intent digest (`67d3013`, `e6db439`); the refusal is covered by contract tests, not by an on-chain run. One transfer of 10 atomic `ORBLZ` on this set reached `COMPLETED` from a local web instance: [record](../testing/web-verification.md#layerzero-and-axelar-in-the-web-app-2026-12-25-and-2026-12-26-utc).

## Worked example

In live proof `L06`, shared `TreasuryPolicy` `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ` dispatches through `RailLayerzero` (`CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR`), sending `1000000` atomic (`0.1000000 ORBLZ` on 7-decimal SAC `CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO`) with `DEFAULT_LZ_RECEIVE_GAS=800_000`.

## Expected result

LayerZero V2 delivers the cross-chain message to Sepolia `OrbitraTestOFT` (`0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342`), scaling `7 -> 6` decimals and minting `100000` atomic (`0.100000 ORBLZ`) to the recipient.

## Failure path

Amounts with 7th-digit dust (not divisible by `10`), out-of-range amounts (`< 10` or `> 10000000`), or unsupported directions (`422 UNSUPPORTED_ROUTE`) are rejected before dispatch. Non-endpoint delivery calls (`0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299`) and replay attempts revert on L1, and insufficient receive gas or disabled route state fails closed.

## Related evidence

Live testnet proof `L06` verifies the `0.1000000 ORBLZ` (`1000000` atomic) -> `100000` Sepolia mint through shared `TreasuryPolicy` `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`. See `docs/reference/release-evidence.md`, `docs/reference/contract-addresses.md`, and `config/testnet.r2.1.manifest.json`.
