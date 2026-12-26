# Axelar ITS

Axelar Interchain Token Service (ITS) moves test `ORBAX` from `stellar-2026-q1-2` to `ethereum-sepolia` via the two-hop Axelar Hub path on route `its-stellar-sepolia-orbax-v1` (`TRANSFER`, `6 -> 6`, min `1`, max `1000000`, `LIVE_VERIFIED`).

## Prerequisites

- Verified Axelar Stellar Testnet contracts: ITS `CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP` and Gateway `CB2JYOOZPHO43R57TC5PXV22QICKIDC5NKRF62BZG2J6JYFUIQPIAYY3`.
- Shared Soroban `TreasuryPolicy` `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ` upgraded and bound to `RailAxelar` (`pin_wasm` `3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f`, `upgrade` `f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2`, `set_rails` `e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2`).
- Deployed Tallyrail Axelar contracts: Soroban `RailAxelar` `CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE`, Stellar `ORBAX` ITS token `CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4` (`tokenId` `0x665fee1f4ee6f3ddfe9ac78dd75886d1e4b48b066698602295e10dfbfe5e144c`), and Sepolia `ORBAX` `InterchainToken` `0xd1b6312217c8ce503be60a067a3b70a663941d8a`.

The manifest and the web app now name the 2026-12-26 UTC set: treasury `CBSPLLAOLEY2AEYMXYXT7NGZD5GE35HKCG6K5HAQ4QLSKFIZ3UQLE45E`, `RailAxelar` `CCFOTSI62SW5PJ47GFWJKV76BEMU766UYTATOFLO2OR4WMLQNEFQG5OX`, `ORBAX` ITS `CCQNIZ7CJRSAJV4TC6YTFS3HPUPJI2N6RGLDGA46S22FRDWAQI457OJQ` (`tokenId` `0xf402a7d9efd6a58ba94c43ea40f898d77258071870f27f59b73d59f2c6a927e4`) and Sepolia `InterchainToken` `0x11E2d9C7f2f50D03688D3BC0D10A524C7a694300` (see [contract addresses](../reference/contract-addresses.md)). The addresses on this page are the R2.1 set that `L07` and the public site use.

The app's rail keeps its own replay key per intent digest (`985fd2f`); the refusal is covered by contract tests, not by an on-chain run. One transfer of 1 atomic `ORBAX` on this set reached `COMPLETED` from a local web instance: [record](../testing/web-verification.md#layerzero-and-axelar-in-the-web-app-2026-12-25-and-2026-12-26-utc).

## Worked example

In live proof `L07`, shared `TreasuryPolicy` `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ` dispatches through `RailAxelar` (`CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE`), burning `1000000` atomic (`1.000000 ORBAX`) on Stellar ITS (`CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4`) with `6 -> 6` decimal parity (`SendToHub` via Axelar Hub).

## Expected result

Axelar ITS approves and executes the interchain transfer on Ethereum Sepolia, minting `1000000` atomic (`1.000000 ORBAX`) on `InterchainToken` `0xd1b6312217c8ce503be60a067a3b70a663941d8a`.

## Failure path

Out-of-range amounts (`< 1` or `> 1000000`), unsupported directions (`422 UNSUPPORTED_ROUTE`), or disabled route state fail closed without burning `ORBAX`. Invalid gateway proofs or unauthorized callers revert on L1.

## Related evidence

Live testnet proof `L07` verifies Stellar `ORBAX` burn and Sepolia `InterchainToken` mint through shared `TreasuryPolicy` `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`. See `docs/reference/release-evidence.md`, `docs/reference/contract-addresses.md`, and `config/testnet.r2.1.manifest.json`.
