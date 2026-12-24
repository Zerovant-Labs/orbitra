# Proof Index

> Superseding note, 2026-12-24: the values below are the dated R2.1 set. The current manifest names a newer CCTP set ([addresses](../reference/contract-addresses.md#current-manifest-2026-12-24), [web record](../testing/web-verification.md)).

## R4 CCTP round trip (2026-12-23, CLI-driven)

Record with all transactions: [cctp-live.md](../../evidence/e01/testnet/cctp-live.md). Source `5567fe0`. The API, indexer and web app were not in the run.

| Flow | Key transaction |
| :--- | :--- |
| Stellar to Sepolia, 1 USDC, executed and withdrawn | dispatch [`f72160cf...`](https://stellar.expert/explorer/testnet/tx/f72160cfbf26c3e16d2bb90a93611fcf14852eb3b165f9088c09f3af8efdccc0), withdraw [`0x581d0067...`](https://sepolia.etherscan.io/tx/0x581d0067244036efbfa396f6ad3ae3a63468ed5bc8153fb45e7b43be5e43f803) |
| Stellar to Sepolia, 2 USDC, rejected and reclaimed | dispatch [`00e680fe...`](https://stellar.expert/explorer/testnet/tx/00e680feed2771af52fb7a988ccaba505ae905857c0db9c9c7774c396c9ab1cf), reclaim [`0x541e4ea1...`](https://sepolia.etherscan.io/tx/0x541e4ea190d22f170db0053ca8b437da880705093777dfc4cc5ca39a4f1874bd) |
| Sepolia to Stellar, 2 USDC | burn [`0x50bb4e6d...`](https://sepolia.etherscan.io/tx/0x50bb4e6dd35d4a90cc9edc350b7918c9a28fb10a0e92eae03724344fdc200d19), `mint_and_forward` [`8156acc6...`](https://stellar.expert/explorer/testnet/tx/8156acc6f7af8a36c8677ea6b8c52f63b63d68635f0e6630ab5128e055861e0b) |

Every deployed address and transaction hash below comes directly from [config/testnet.r2.1.manifest.json](../../config/testnet.r2.1.manifest.json), verified official primary sources, and [evidence/lead/live/L01.json](../../evidence/lead/live/L01.json) through [L08.json](../../evidence/lead/live/L08.json).

**Labeling rule:** `L01`-`L08` are **`HISTORICAL R2.1`** testnet proofs (commit `563cc69461721fc04ed391f0e806f5b3ff4a2f8f`, observed `2026-12-18T17:00:30Z`). Fresh R3 proofs (`L-R3-01`..`L-R3-13`) are **`PENDING`**.

## Manifest Binding (`R2.1`)

- `mode`: `TESTNET`
- `revision`: `R2.1`
- `epoch`: `0x1111111111111111111111111111111111111111111111111111111111111111`
- `specDigest`: `e031886a57b05f289cb1cb14c5596d9c3ff36b16d4f267c2b48fc416806cd691`
- `configDigest`: `a9c250ca46b956b353fd8f6f9f1b8a12be839a6547a95a9fa9185428bd69441c`
- `operatorApproval`: `TESTNET_FOUNDER_AUTHORIZED`

## Deployed Orbitra Contracts (`R2.1`)

| Component | Network | Address | WASM Hash (Soroban only) |
|---|---|---|---|
| `TreasuryPolicy` | `stellar:testnet` | [`CBLCHD...URGE4AZ`](https://stellar.expert/explorer/testnet/contract/CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ) | `3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f` |
| `RailCctp` | `stellar:testnet` | [`CBZVAT...YWTA4T`](https://stellar.expert/explorer/testnet/contract/CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T) | `9416fd672f30b60fd2a6637f083516bfca0bb85d943da3987efaa3912501edfc` |
| `RailLayerzero` | `stellar:testnet` | [`CAERXR...JBTAQR`](https://stellar.expert/explorer/testnet/contract/CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR) | `0b17947f33ff00fbdda4627a65638efca1e754d1d82a1c7de06064384f5eeaa5` |
| `RailAxelar` | `stellar:testnet` | [`CBLEAR...TAVTDE`](https://stellar.expert/explorer/testnet/contract/CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE) | `91751ec82b740bd7037b10d4107916e28041d54cf3a23485486405f675e88fa8` |
| `ORBLZ` SAC | `stellar:testnet` | [`CBLUMD...HHHKO`](https://stellar.expert/explorer/testnet/contract/CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO) | N/A |
| `ORBAX` ITS | `stellar:testnet` | [`CAI6IJ...JQJY4`](https://stellar.expert/explorer/testnet/contract/CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4) | N/A |
| `OrbitraVault` | `eip155:11155111` | [`0x1324...7Da7BA`](https://sepolia.etherscan.io/address/0x1324eE360C5e0B18fc793DE9712F3266447Da7BA) | N/A |
| `ReferenceDeposit` | `eip155:11155111` | [`0x2A49...838F7d`](https://sepolia.etherscan.io/address/0x2A4951dec50691aCe423b828eDeA7bb190838F7d) | N/A |
| `OrbitraTestOFT` | `eip155:11155111` | [`0x48b4...a8342`](https://sepolia.etherscan.io/address/0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342) | N/A |
| `ORBAX` InterchainToken | `eip155:11155111` | [`0xd1b6...41d8a`](https://sepolia.etherscan.io/address/0xd1b6312217c8ce503be60a067a3b70a663941d8a) | N/A |

Note: the R3 engineering baseline states that `UsedDigest(BytesN<32>)` replay hardening exists in Soroban rail source files, while live R2.1 testnet addresses still run prior bytecode.

## Upstream Protocol Addresses (`stellar:testnet`, Verified 2026-12-19)

Source: verified official primary sources

- **Circle CCTP (Domain `27`):**
  - `TokenMessengerMinter`: `CDNG7HXAPBWICI2E3AUBP3YZWZELJLYSB6F5CC7WLDTLTHVM74SLRTHP`
  - `MessageTransmitter`: `CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY`
  - `CctpForwarder`: `CA66Q2WFBND6V4UEB7RD4SAXSVIWMD6RA4X3U32ELVFGXV5PJK4T4VSZ`
- **Axelar ITS (`stellar-2026-q1-2`, Hub mode only):**
  - Gateway: `CB2JYOOZPHO43R57TC5PXV22QICKIDC5NKRF62BZG2J6JYFUIQPIAYY3`
  - Gas Service: `CCLZOCGHHC6F6JCZHEUP53LDQHRBPPCNRYXOVFZFS3O63OGRC47CKCGV`
  - XLM: `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`
- **LayerZero V2:** EIDs `40600` -> `40161` (live peers and DVN/executor config flagged for re-verification before `W2-B`).

## `HISTORICAL R2.1` Live Proofs (`L01`-`L08`)

All records observed `2026-12-18T17:00:30Z`, `result: PASSED`, `commit: 563cc69461721fc04ed391f0e806f5b3ff4a2f8f`.

| Case | Tag | Route / Scope | Step & Explorer Link | Output Digest | Notes / Limitations |
|---|---|---|---|---|---|
| [L01](../../evidence/lead/live/L01.json) | `HISTORICAL R2.1` | Soroban governance (`TreasuryPolicy` + rails) | `pin_wasm`/`upgrade` [`f3cd5955...1de67e2`](https://stellar.expert/explorer/testnet/tx/f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2); `set_rails` [`e78ed10b...8f948b2`](https://stellar.expert/explorer/testnet/tx/e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2) | `0x08c42e...3b1eab2` | Shared `TreasuryPolicy` controlled by one test admin key |
| [L02](../../evidence/lead/live/L02.json) | `HISTORICAL R2.1` | `cctp-sepolia-stellar-usdc-v1` | Std burn [`0x199608...66f11e`](https://sepolia.etherscan.io/tx/0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e) -> `mint_and_forward` [`3667e3b2...bd47fc`](https://stellar.expert/explorer/testnet/tx/3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc); Fast burn [`0x880219...105148`](https://sepolia.etherscan.io/tx/0x880219d93b6e2f02b3ea83417363349d2df709a2ed7c1b25775e951e34105148) -> mint [`4f3db684...51763`](https://stellar.expert/explorer/testnet/tx/4f3db6847737caf30be3cddeea7683cfe9f79cd162590cef6da96a4501d51763) | `0x84a649...48b5949` | `TRANSFER`-only; no downstream reclaim fallback |
| [L03](../../evidence/lead/live/L03.json) | `HISTORICAL R2.1` | `cctp-stellar-sepolia-usdc-v1` (`1.0000000 USDC` `COMPLETED`) | Dispatch [`fb38c032...81a2a`](https://stellar.expert/explorer/testnet/tx/fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a) -> `receiveCctp` [`0x700cce...eb65e`](https://sepolia.etherscan.io/tx/0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e) -> `execute` [`0x91659b...7e8cf1`](https://sepolia.etherscan.io/tx/0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1) -> `withdraw` [`0x32b568...56fe7f`](https://sepolia.etherscan.io/tx/0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f) | `0x674f12...ddb3b7` | Testnet USDC; Circle Iris sandbox latency applies |
| [L04](../../evidence/lead/live/L04.json) | `HISTORICAL R2.1` | `cctp-stellar-sepolia-usdc-v1` (`2.0000000 USDC` `RECLAIMED`) | Dispatch [`dc643296...8391d7`](https://stellar.expert/explorer/testnet/tx/dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7) -> `receiveCctp` [`0xabd36f...aec6cf`](https://sepolia.etherscan.io/tx/0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf) -> `execute` rejected (`RECOVERABLE`) [`0x96386b...ae1832`](https://sepolia.etherscan.io/tx/0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832) -> `reclaim` [`0x11397b...ff19fc`](https://sepolia.etherscan.io/tx/0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc) | `0x36e11c...0f9518` | Reclaim applies strictly to outbound CCTP `ReferenceDeposit` via `OrbitraVault` after `86400s` timelock eligibility |
| [L05](../../evidence/lead/live/L05.json) | `HISTORICAL R2.1` | Adversarial L1 reverts + Soroban `--send=no` | Duplicate `receiveCctp` [`0x65dab2...a085f4`](https://sepolia.etherscan.io/tx/0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4) (`status 0x0`); non-endpoint `lzReceive` [`0xe587f5...59299`](https://sepolia.etherscan.io/tx/0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299) (`status 0x0`) | `0x07126c...d7825` | Soroban checks at ledger `6317915` (`closeTime: 1797613230`, `policyVersion: 4`) were read-only `--send=no` simulations (`zeroBroadcast: true`), not paid failed L1 txs |
| [L06](../../evidence/lead/live/L06.json) | `HISTORICAL R2.1` | `oft-stellar-sepolia-orblz-v1` (`0.1000000 ORBLZ`) | Dispatch [`8b1691b3...193c28`](https://stellar.expert/explorer/testnet/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28) ([LZ Scan](https://testnet.layerzeroscan.com/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28)) -> `lzReceive` [`0x44782e...504ff8`](https://sepolia.etherscan.io/tx/0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8) | `0xfc00cf...aaf26f` | `1000000` atomic -> `100000` minted (`DEFAULT_LZ_RECEIVE_GAS=800000`); `TRANSFER`-only; no reverse OFT |
| [L07](../../evidence/lead/live/L07.json) | `HISTORICAL R2.1` | `its-stellar-sepolia-orbax-v1` (`1.000000 ORBAX`) | Dispatch [`a1210f8e...4f0ff8`](https://stellar.expert/explorer/testnet/tx/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8) ([Axelarscan](https://testnet.axelarscan.io/gmp/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8)) -> Sepolia mint [`0xbaced0...b02bbe3`](https://sepolia.etherscan.io/tx/0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3) | `0x462e23...ed97d` | Two-hop Hub path `stellar-2026-q1-2 -> axelar -> ethereum-sepolia`; `1000000` atomic exact; `TRANSFER`-only; no reverse ITS |
| [L08](../../evidence/lead/live/L08.json) | `HISTORICAL R2.1` | PostgreSQL 17, indexer, SDK parity | References `L03` [`fb38c032...81a2a`](https://stellar.expert/explorer/testnet/tx/fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a) and `L04` [`dc643296...8391d7`](https://stellar.expert/explorer/testnet/tx/dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7) | `0x3871b6...0e268` | `34` forced-RLS tables, `5` live intents, `12` confirmed txs, `5` receipts, `1` `RECLAIMED` claim, `10` ledger postings, `5` chained audits, `restartVerified: true`, `sdkParityVerified: true` |

### `L05` Soroban Read-Only Simulation Details (`--send=no`, zero broadcast)

- Contract: `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`
- Ledger sequence: `6317915`, close time: `1797613230`, policy version: `4`
- `approve(gross=40000001)` -> `HostError: Error(Contract, #6)` (Amount / 7th-decimal dust)
- `approve(minimum=50000 < rules.minimum=100000)` -> `HostError: Error(Contract, #7)` (Budget)
- `reserve(gross=40000000 unapproved)` -> `HostError: Error(Contract, #8)` (Approval)

## Revision-Specific Proof Matrix (`REL-20`)

One row per enabled route. Every proof below is `HISTORICAL R2.1` (commit `563cc69461721fc04ed391f0e806f5b3ff4a2f8f`). No row has a current-revision proof: the R3 re-proofs are `PENDING`, and this page makes no claim that the current build matches R2.1 bytecode.

| Route | Revision / proof status | Assets | Direction | Authority | Positive proof | Negative proof | Recovery |
|---|---|---|---|---|---|---|---|
| `cctp-stellar-sepolia-usdc-v1` | `R2.1` historical; current `PENDING` | USDC (7 decimals Stellar, 6 Sepolia) | Stellar -> Sepolia | Soroban `TreasuryPolicy` approval, reservation and dispatch | [L03](../../evidence/lead/live/L03.json) `COMPLETED` | [L05](../../evidence/lead/live/L05.json): Soroban `--send=no` simulations rejected dust (`#6`), minimum (`#7`) and unapproved reserve (`#8`); duplicate `receiveCctp` reverted on Sepolia | Supported for `REFERENCE_DEPOSIT` only: [L04](../../evidence/lead/live/L04.json) `RECLAIMED` |
| `cctp-sepolia-stellar-usdc-v1` | `R2.1` historical; current `PENDING` | USDC | Sepolia -> Stellar | Sepolia EOA signature (assisted funding); no Stellar policy enforcement | [L02](../../evidence/lead/live/L02.json) | None recorded | Unsupported |
| `oft-stellar-sepolia-orblz-v1` | `R2.1` historical; current `PENDING` | `ORBLZ` test token | Stellar -> Sepolia only | Soroban `TreasuryPolicy` dispatch | [L06](../../evidence/lead/live/L06.json) | [L05](../../evidence/lead/live/L05.json): non-endpoint `lzReceive` reverted on Sepolia | Unsupported |
| `its-stellar-sepolia-orbax-v1` | `R2.1` historical; current `PENDING` | `ORBAX` test token | Stellar -> Sepolia only | Soroban `TreasuryPolicy` dispatch | [L07](../../evidence/lead/live/L07.json) | None recorded | Unsupported |

"None recorded" means no expected-failure proof exists for that route, not that none was attempted. A capability shown as enabled in the app needs all of these columns filled for the revision it runs, or an explicit `Unsupported` result.

## R4 testnet records (2026-12-23, policy only)

These prove nothing about any route.

| Record | Contract | Shown | Not shown |
|---|---|---|---|
| [Deployment](../../evidence/e01/testnet/deployment.md) | [`CAMUPS...AXK5LH`](https://stellar.expert/explorer/testnet/contract/CAMUPS6RILZ4FQMCZUACSPMG53VNWQNM4B7SRF4ZGMMOF6B72EAXK5LH) | deploy, `pin_wasm`, admin pause and unpause confirmed; outsider refused at simulation | activation, rails, transfer, quorum |
| [Upgrade rehearsal](../../evidence/e01/testnet/upgrade-rehearsal.md) | [`CCZXLF...R6HGR`](https://stellar.expert/explorer/testnet/contract/CCZXLFVRJXDGY6SBTXDRHXFERRUMMUANKALMTEKDT7LVRQNWO7QR6HGR) | V1 to V2 to V1 confirmed; state commitment, admins version, rails and pause mask unchanged | survival of holds or claims, `upgrade_bound` quorum path |

## Fresh R3 Live Proofs (`L-R3-01`..`L-R3-13`)

Overall status: **`PENDING`**. The tracked [`evidence/r3/index.json`](../../evidence/r3/index.json) has no records, so `scripts/verify-evidence-r3.mjs` fails. Partial live runs recorded locally in untracked `evidence/r3/` files on `https://orbitra.zerovant-labs.tech` (`2026-12-20`) are listed below; the complete `13/13` matrix awaits final partner execution and timelock elapsed verification.

| Case ID | Status | Scope Recorded in R3 Runs | Evidence File |
|---|---|---|---|
| `L-R3-01` | `PENDING (PARTIAL)` | Self-service SEP-10 org `R3 Live` (`b3e2593b-545c-46b5-b208-4b0aacb5fad3`) registered via Varial (`GBQP5DB5...PIHP3C`, HTTP `201`); invite/cross-org/epoch checks pending | Local `evidence/r3/L-R3-01.json` |
| `L-R3-02` | `PENDING (PARTIAL)` | User-signed `CreateContractV2` tx `946e0b472431c65dcfd77404ab6b4d16e3ee22d598d6ac45357f76b730a3318b` -> `CDSJ2VM6UWA6DWE67OTHUX2TD4JILQRO7Q2V2CBGAYLS73JKYKVDUG2A` (`orb_treasury` `60c03fe9-d356-4b7b-8454-60ce68134a59`); funding tx pending | Local `evidence/r3/L-R3-02.json` |
| `L-R3-03` | `PENDING` | Not yet executed | `PENDING` |
| `L-R3-04` | `PENDING` | Not yet executed | `PENDING` |
| `L-R3-05` | `PENDING` | Not yet executed | `PENDING` |
| `L-R3-06` | `PENDING` | Not yet executed | `PENDING` |
| `L-R3-07` | `PENDING` | Not yet executed | `PENDING` |
| `L-R3-08` | `PENDING (PARTIAL)` | `2.0 USDC` source burn dispatched (`79380e93502d0e28f6e701b7946b46f3190e90a40b9b0523e5b2060612a3caf2`), Iris V2 attestation complete (`0xd3026f4704508094009ade6119f76711d8ad9b85d2e9474da43de430d9346be2`); `OrbitraVault.receiveCctp` and `86400s` timelock reclaim pending partner run | Local `evidence/r3/L-R3-08.json` |
| `L-R3-09` | `PENDING` | `/app` wallet discovery via `@creit.tech/stellar-wallets-kit` `2.8.0` (Varial, xBull, Hana, Albedo, LOBSTR, lazy-loaded Stellar WalletConnect QR) + EIP-6963 (narrowed `SE-R3-01`); 5-wallet live tx matrix pending | `PENDING` |
| `L-R3-10` | `PENDING` | Not yet executed | `PENDING` |
| `L-R3-11` | `PENDING` | Not yet executed | `PENDING` |
| `L-R3-12` | `PENDING` | Not yet executed | `PENDING` |
| `L-R3-13` | `PENDING` | Not yet executed | `PENDING` |
