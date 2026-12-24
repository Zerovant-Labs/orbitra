# Contract addresses

Upstream provider addresses are pinned from official registries, and Orbitra treasury, rail, token, and vault deployments are live on Stellar Testnet and Ethereum Sepolia.

## Current manifest (2026-12-24)

[`config/testnet.manifest.json`](../../config/testnet.manifest.json) now names the set that the web app used for CCTP on 2026-12-23 and 2026-12-24. Its spec digest is `ccbe3abfe99b...`. Its `revision` field still reads `R2.1`; the label does not identify the deployment. The older list below is the dated R2.1 set in [`config/testnet.r2.1.manifest.json`](../../config/testnet.r2.1.manifest.json).

| Component | Address |
|---|---|
| `TreasuryPolicy` | [`CAK6JCTVEZZBEZTURGTC5UCTUUCXWRL456MUB7P3RWP4C5PCCAW6F2CT`](https://stellar.expert/explorer/testnet/contract/CAK6JCTVEZZBEZTURGTC5UCTUUCXWRL456MUB7P3RWP4C5PCCAW6F2CT) |
| `RailCctp` | [`CCPPW5NPAPEZWR6QHL53K5YYUYANU4INLQA2EQXULPLWYN2T7R7ZHXIS`](https://stellar.expert/explorer/testnet/contract/CCPPW5NPAPEZWR6QHL53K5YYUYANU4INLQA2EQXULPLWYN2T7R7ZHXIS) |
| `OrbitraVault` | [`0x6d2f3Df176f810D52Da3771F5C391616e79e3bCe`](https://sepolia.etherscan.io/address/0x6d2f3Df176f810D52Da3771F5C391616e79e3bCe) |
| `ReferenceDeposit` | [`0xA15a818c7DB36609D94090B682654e8878F786F5`](https://sepolia.etherscan.io/address/0xA15a818c7DB36609D94090B682654e8878F786F5) |

The LayerZero and Axelar entries are unchanged, and their rails are bound to the R2.1 treasury. Transactions: [signed record](../../evidence/e01/testnet/web-release.json) and [web verification](../testing/web-verification.md).

## Prerequisites

- Verify contract IDs and code hashes against `config/testnet.manifest.json` prior to enabling any route.
- Confirm `TreasuryPolicy` governance transactions (`pin_wasm`, `upgrade`, `set_rails`) match the active Stellar Testnet deployment before dispatching across shared rails.

## Worked example

- **Circle CCTP V2 Stellar Testnet**: Messenger `CDNG7HXAPBWICI2E3AUBP3YZWZELJLYSB6F5CC7WLDTLTHVM74SLRTHP`, Transmitter `CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY`, Forwarder `CA66Q2WFBND6V4UEB7RD4SAXSVIWMD6RA4X3U32ELVFGXV5PJK4T4VSZ`.
- **Circle CCTP V2 Sepolia**: Messenger `0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA`, Transmitter `0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275`.
- **LayerZero V2 Stellar Testnet Endpoint**: `CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV` (Sepolia `0x6edce65403992e310a62460808c4b910d972f10f`).
- **Axelar ITS Stellar Testnet**: ITS `CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP`, Gateway `CB2JYOOZPHO43R57TC5PXV22QICKIDC5NKRF62BZG2J6JYFUIQPIAYY3`.
- **Orbitra Stellar Testnet (Soroban)**:
  - `TreasuryPolicy` (shared across CCTP, LayerZero `L06`, and Axelar `L07`): `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`
    - `pin_wasm`: `3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f`
    - `upgrade`: `f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2`
    - `set_rails`: `e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2`
  - `RailCctp`: `CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T`
  - `RailLayerzero`: `CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR` (`ORBLZ` SAC `CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO`)
  - `RailAxelar`: `CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE` (`ORBAX` ITS `CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4`, `tokenId` `0x665fee1f4ee6f3ddfe9ac78dd75886d1e4b48b066698602295e10dfbfe5e144c`)
- **Orbitra Ethereum Sepolia**:
  - `OrbitraVault`: `0x1324eE360C5e0B18fc793DE9712F3266447Da7BA`
  - `ReferenceDeposit`: `0x2A4951dec50691aCe423b828eDeA7bb190838F7d`
  - `OrbitraTestOFT`: `0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342`
  - `ORBAX` `InterchainToken`: `0xd1b6312217c8ce503be60a067a3b70a663941d8a`

## Expected result

Enabled routes bind strictly to the verified manifest addresses above; disabled routes refuse quotes and dispatches until deployment addresses are bound in the verified manifest.

## Failure path

A testnet reset invalidates prior contract IDs and disables affected routes until redeployed and re-verified.

## Related evidence

See `docs/reference/release-evidence.md` and `config/testnet.r2.1.manifest.json` for `TreasuryPolicy` governance hashes and live verification records `L01`-`L08`.
