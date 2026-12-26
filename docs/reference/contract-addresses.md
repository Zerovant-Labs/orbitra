# Contract addresses

Upstream provider addresses are pinned from official registries, and Tallyrail treasury, rail, token, and vault deployments are live on Stellar Testnet and Ethereum Sepolia.

## Current manifest (2026-12-24)

[`config/testnet.manifest.json`](../../config/testnet.manifest.json) now names the set that the web app used for CCTP on 2026-12-23 and 2026-12-24. Its spec digest is `ccbe3abfe99b...`. Its `revision` field still reads `R2.1`; the label does not identify the deployment. The older list below is the dated R2.1 set in [`config/testnet.r2.1.manifest.json`](../../config/testnet.r2.1.manifest.json).

| Component | Address |
|---|---|
| `TreasuryPolicy` | [`CAK6JCTVEZZBEZTURGTC5UCTUUCXWRL456MUB7P3RWP4C5PCCAW6F2CT`](https://stellar.expert/explorer/testnet/contract/CAK6JCTVEZZBEZTURGTC5UCTUUCXWRL456MUB7P3RWP4C5PCCAW6F2CT) |
| `RailCctp` | [`CBXZQJMBIZ5XTGURQMESQWF3GAU6J6AB4ESGMVWE45JK4CAEEXDLMYAS`](https://stellar.expert/explorer/testnet/contract/CBXZQJMBIZ5XTGURQMESQWF3GAU6J6AB4ESGMVWE45JK4CAEEXDLMYAS) |
| `OrbitraVault` | [`0x6d2f3Df176f810D52Da3771F5C391616e79e3bCe`](https://sepolia.etherscan.io/address/0x6d2f3Df176f810D52Da3771F5C391616e79e3bCe) |
| `ReferenceDeposit` | [`0xA15a818c7DB36609D94090B682654e8878F786F5`](https://sepolia.etherscan.io/address/0xA15a818c7DB36609D94090B682654e8878F786F5) |

The manifest, `compose.yaml` and the web app name this CCTP set. `CAK6...` is a CCTP treasury only. LayerZero and Axelar each use their own treasury, listed below.

### LayerZero and Axelar in the app (2026-12-26 UTC)

Both treasuries were created through the web app's create flow on a local instance, so they exist in that instance's database only. A new database creates its own: see [deployment](../operators/deployment.md#a-fresh-database-creates-its-own-layerzero-and-axelar-treasuries).

| Component | Address |
|---|---|
| `TreasuryPolicy` (LayerZero) | [`CBZO4NGZJA5UCWCT54KL5MFQLGJR5PMGH3CVJA3UFOWBUG3OAV2MC7EB`](https://stellar.expert/explorer/testnet/contract/CBZO4NGZJA5UCWCT54KL5MFQLGJR5PMGH3CVJA3UFOWBUG3OAV2MC7EB) |
| `RailLayerzero` | [`CAOU3L5KR4BTPABLNMVFGTH74XUTC6LCYXILITFIE3WPW5KBZ2PETA2K`](https://stellar.expert/explorer/testnet/contract/CAOU3L5KR4BTPABLNMVFGTH74XUTC6LCYXILITFIE3WPW5KBZ2PETA2K) |
| `ORBLZ` SAC | [`CBVS44AT2ZSSGX473ZEHP3SOFU6DC7ISWRNP2J7MT3MRY5ZJ7XZXY5KO`](https://stellar.expert/explorer/testnet/contract/CBVS44AT2ZSSGX473ZEHP3SOFU6DC7ISWRNP2J7MT3MRY5ZJ7XZXY5KO) |
| `OrbitraTestOFT` | [`0x50B497Eb474bF1989DF9bd0f0EBA6208B8E2D350`](https://sepolia.etherscan.io/address/0x50B497Eb474bF1989DF9bd0f0EBA6208B8E2D350) |
| `TreasuryPolicy` (Axelar) | [`CBSPLLAOLEY2AEYMXYXT7NGZD5GE35HKCG6K5HAQ4QLSKFIZ3UQLE45E`](https://stellar.expert/explorer/testnet/contract/CBSPLLAOLEY2AEYMXYXT7NGZD5GE35HKCG6K5HAQ4QLSKFIZ3UQLE45E) |
| `RailAxelar` | [`CCFOTSI62SW5PJ47GFWJKV76BEMU766UYTATOFLO2OR4WMLQNEFQG5OX`](https://stellar.expert/explorer/testnet/contract/CCFOTSI62SW5PJ47GFWJKV76BEMU766UYTATOFLO2OR4WMLQNEFQG5OX) |
| `ORBAX` ITS (`tokenId` `0xf402a7d9efd6a58ba94c43ea40f898d77258071870f27f59b73d59f2c6a927e4`) | [`CCQNIZ7CJRSAJV4TC6YTFS3HPUPJI2N6RGLDGA46S22FRDWAQI457OJQ`](https://stellar.expert/explorer/testnet/contract/CCQNIZ7CJRSAJV4TC6YTFS3HPUPJI2N6RGLDGA46S22FRDWAQI457OJQ) |
| `ORBAX` InterchainToken | [`0x11E2d9C7f2f50D03688D3BC0D10A524C7a694300`](https://sepolia.etherscan.io/address/0x11E2d9C7f2f50D03688D3BC0D10A524C7a694300) |

`RailCctp` was replaced on 2026-12-25 UTC (same treasury, vault and reference deposit). The transactions recorded on 2026-12-23 and 2026-12-24 went through the previous rail `CCPPW5NPAPEZWR6QHL53K5YYUYANU4INLQA2EQXULPLWYN2T7R7ZHXIS`: [signed record](../../evidence/e01/testnet/web-release.json) and [web verification](../testing/web-verification.md).

One transfer of 1 USDC went through the new rail with the Stellar CLI: dispatch [`a2c58c55…5db9d1`](https://stellar.expert/explorer/testnet/tx/a2c58c55ea74dac9bc862de4889937c3ab618e5b10c1fe0be7bf44188f5db9d1), mint [`0x9a99dfa6…d0e9ac`](https://sepolia.etherscan.io/tx/0x9a99dfa66ffe092bc536c7dc6963e7dd235d5d3e8960b1f6349a73f0a1d0e9ac), deposit applied [`0x826e9385…3adc67`](https://sepolia.etherscan.io/tx/0x826e9385c4147be46676e480077415cba68a5f523485a062c77abf1d613adc67). No signed record covers it.

One smallest transfer on each route reached `COMPLETED` in the app: [run record](../testing/web-verification.md#layerzero-and-axelar-in-the-web-app-2026-12-25-and-2026-12-26-utc).

## Deployed and CLI-tested, not configured in the app (2026-12-25 UTC)

The two sets below are on testnet. The manifest, `compose.yaml`, the web app, the API and the public site do not use them. The 2026-12-26 LayerZero set reuses this `ORBLZ` SAC.

### LayerZero set

A separate treasury that only sends over LayerZero.

| Component | Address |
|---|---|
| `TreasuryPolicy` | [`CBUJO53ERDZSNGUIDA6NZ3TCGSEUNE6GMZBKLR3E25HG2DKWVX7MSYCC`](https://stellar.expert/explorer/testnet/contract/CBUJO53ERDZSNGUIDA6NZ3TCGSEUNE6GMZBKLR3E25HG2DKWVX7MSYCC) |
| `RailLayerzero` | [`CC5KYOMARTCLMO3D52LRDZNXOCXGNU6YAMSVSNNO2QOVCDGXBXWLVZDD`](https://stellar.expert/explorer/testnet/contract/CC5KYOMARTCLMO3D52LRDZNXOCXGNU6YAMSVSNNO2QOVCDGXBXWLVZDD) |
| `ORBLZ` SAC (issuer `GBW7UPV5BPIAQNEGV6UJY2GAM6R2IKYL3HG4KETB23V6MP5KVU6TZSIZ`) | [`CBVS44AT2ZSSGX473ZEHP3SOFU6DC7ISWRNP2J7MT3MRY5ZJ7XZXY5KO`](https://stellar.expert/explorer/testnet/contract/CBVS44AT2ZSSGX473ZEHP3SOFU6DC7ISWRNP2J7MT3MRY5ZJ7XZXY5KO) |
| `OrbitraTestOFT` | [`0x1607b2D4711bDf78B1A7566FE62d69B2d181Ad96`](https://sepolia.etherscan.io/address/0x1607b2D4711bDf78B1A7566FE62d69B2d181Ad96) |

One smallest transfer (10 atomic on Stellar, 1 minted on Sepolia): dispatch [`75f7879a…3631db`](https://stellar.expert/explorer/testnet/tx/75f7879ae80fa5f0a12a2d3f9f18a1a24fc73087e492690dac34cf370e3631db), mint [`0xacdd4fe9…5d756e`](https://sepolia.etherscan.io/tx/0xacdd4fe93f2ed2f456d49f6bf0fc2d0a52347540962a40cfa70d5bffd45d756e). Sent with the Stellar CLI; no signed record covers it.

### Axelar set

A separate treasury that only sends over Axelar, with a new `ORBAX` interchain token (`tokenId` `0x1de38ff4923035a1923a87bbdc1ee92ad471c42b007ef1e3d9c4313810472934`).

| Component | Address |
|---|---|
| `TreasuryPolicy` | [`CCWKONMYEMDF7N5TDNHWB6CBUMJRDF3HPG43POOMSBF2DKWA47TOMQOX`](https://stellar.expert/explorer/testnet/contract/CCWKONMYEMDF7N5TDNHWB6CBUMJRDF3HPG43POOMSBF2DKWA47TOMQOX) |
| `RailAxelar` | [`CD66YZDOIBTGKN3ADUWWTQDH3H3MQ3VENUUJV2F77QEK66QI5T3GMM27`](https://stellar.expert/explorer/testnet/contract/CD66YZDOIBTGKN3ADUWWTQDH3H3MQ3VENUUJV2F77QEK66QI5T3GMM27) |
| `ORBAX` ITS | [`CBDEHONV64PFY7NL3E27WNSLVKDGAZ4L7X6E7LZIH3P4TGOIUZBRUL2U`](https://stellar.expert/explorer/testnet/contract/CBDEHONV64PFY7NL3E27WNSLVKDGAZ4L7X6E7LZIH3P4TGOIUZBRUL2U) |
| `ORBAX` InterchainToken | [`0x2f8019418101851d400B7dF352040E9d65F81D0b`](https://sepolia.etherscan.io/address/0x2f8019418101851d400B7dF352040E9d65F81D0b) |

One smallest transfer (1 atomic unit): dispatch [`6fdfd562…05108d`](https://stellar.expert/explorer/testnet/tx/6fdfd56277bc1798fc948793b20fed5e4b2cdeac570e0d19fa341e8acd05108d), mint [`0x69d9518f…040cc2`](https://sepolia.etherscan.io/tx/0x69d9518f7e5d4fba0f6797e457054956d69c8d22fa9b189a45279b9a09040cc2). Sent with the Stellar CLI; no signed record covers it.

## Prerequisites

- Verify contract IDs and code hashes against `config/testnet.manifest.json` prior to enabling any route.
- Confirm `TreasuryPolicy` governance transactions (`pin_wasm`, `upgrade`, `set_rails`) match the active Stellar Testnet deployment before dispatching across shared rails.

## Worked example

- **Circle CCTP V2 Stellar Testnet**: Messenger `CDNG7HXAPBWICI2E3AUBP3YZWZELJLYSB6F5CC7WLDTLTHVM74SLRTHP`, Transmitter `CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY`, Forwarder `CA66Q2WFBND6V4UEB7RD4SAXSVIWMD6RA4X3U32ELVFGXV5PJK4T4VSZ`.
- **Circle CCTP V2 Sepolia**: Messenger `0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA`, Transmitter `0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275`.
- **LayerZero V2 Stellar Testnet Endpoint**: `CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV` (Sepolia `0x6edce65403992e310a62460808c4b910d972f10f`).
- **Axelar ITS Stellar Testnet**: ITS `CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP`, Gateway `CB2JYOOZPHO43R57TC5PXV22QICKIDC5NKRF62BZG2J6JYFUIQPIAYY3`.
- **Tallyrail Stellar Testnet (Soroban)**:
  - `TreasuryPolicy` (shared across CCTP, LayerZero `L06`, and Axelar `L07`): `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`
    - `pin_wasm`: `3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f`
    - `upgrade`: `f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2`
    - `set_rails`: `e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2`
  - `RailCctp`: `CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T`
  - `RailLayerzero`: `CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR` (`ORBLZ` SAC `CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO`)
  - `RailAxelar`: `CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE` (`ORBAX` ITS `CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4`, `tokenId` `0x665fee1f4ee6f3ddfe9ac78dd75886d1e4b48b066698602295e10dfbfe5e144c`)
- **Tallyrail Ethereum Sepolia**:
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
