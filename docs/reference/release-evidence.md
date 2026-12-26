# Release evidence

Stellar Testnet and Ethereum Sepolia deployments and `L01`-`L08` verification records are published across all four Tallyrail routes.

## Prerequisites

- Live testnet verification covers `L01` through `L08` against deployed Stellar Testnet and Ethereum Sepolia contracts bound in `config/testnet.r2.1.manifest.json`.
- Shared Soroban `TreasuryPolicy` `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ` governance hashes:
  - `pin_wasm`: `3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f`
  - `upgrade`: `f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2`
  - `set_rails`: `e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2`

## Worked example

Verified live proof records:
- `L01`: Deployed policy (`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`) and vault (`0x1324eE360C5e0B18fc793DE9712F3266447Da7BA`) readbacks plus `TreasuryPolicy` `pin_wasm`, `upgrade`, and `set_rails` confirmation.
- `L02`: Sepolia funding (`0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e`) plus Stellar inbound `mint_and_forward` (`3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc`) and outbound CCTP V2 USDC attestation via `RailCctp` (`CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T`).
- `L03`: Outbound dispatch (`fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a`) -> `receiveCctp` (`0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e`) -> `ReferenceDeposit` (`0x2A4951dec50691aCe423b828eDeA7bb190838F7d`) `execute` (`0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1`) with zero remaining claim.
- `L04`: Over-capacity `2.0000000 USDC` dispatch (`dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7`) -> `RECOVERABLE` (`0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832`) and single exact beneficiary reclaim (`0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc`).
- `L05`: Negative proof combining L1 `FAILED` duplicate replay (`0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4`) and non-endpoint spoof (`0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299`) reverts plus Soroban simulation denial checks (`4.0000000 USDC` vs `2.0000000` cap, zero broadcast) with zero unauthorized debit.
- `L06`: LayerZero V2 transfer (`8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28`) via shared `TreasuryPolicy` (`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`) and `RailLayerzero` (`CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR`) sending `1000000` atomic (`0.1000000 ORBLZ` on SAC `CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO`) and minting `100000` atomic on Sepolia `OrbitraTestOFT` (`0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342`, tx `0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8`) with `DEFAULT_LZ_RECEIVE_GAS=800_000`.
- `L07`: Axelar ITS transfer (`a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8`) via shared `TreasuryPolicy` (`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`) and `RailAxelar` (`CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE`) burning `1000000` atomic (`1.000000 ORBAX` on Stellar ITS `CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4`) and minting `1000000` atomic on Sepolia `ORBAX` `InterchainToken` (`0xd1b6312217c8ce503be60a067a3b70a663941d8a`, tx `0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3`).
- `L08`: Restart reconciliation and SDK cross-client receipt parity verified under `evidence/lead/live/L08.json`.

## Expected result

Each live case binds exact on-chain contract addresses, verification metadata, and manifest hashes in `config/testnet.r2.1.manifest.json` and `evidence/lead/live/L01.json`-`L08.json` without exposing private secrets.

## Failure path

In `ORBITRA_MODE=LOCAL`, synthetic fixture scenarios on `/demo` remain isolated from live testnet proof records so no local fixture is mistaken for on-chain evidence.

## Related evidence

See `config/testnet.manifest.json`, `docs/LIMITATIONS.md`, and `docs/reference/contract-addresses.md` for canonical per-case transaction hashes and pinned deployment addresses.
