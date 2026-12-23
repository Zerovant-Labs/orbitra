# Live CCTP round trip, testnet, 2026-12-23

Stellar testnet and Ethereum Sepolia. Test tokens only. Source commit 5567fe0. All 24 transactions below were read back as successful from Horizon and the Sepolia RPC.

## Contracts

| Contract | Address |
|---|---|
| TreasuryPolicy (Stellar) | `CAW3EVJFQC3NYBKYZVE4USPQT4XVAJTZJLZQ2RNXH5IM7TH47NFVCWIT` |
| RailCctp (Stellar) | `CAOD6X273KTJPVJJG2DHBL3HTWQNK4KQ5ZRDK67M7LSXTLDDAJUEC2YR` |
| ReferenceDeposit (Sepolia) | `0xF768D4d5A9A8AA353E609a10B848bAe868eC13B8` |
| OrbitraVault (Sepolia) | `0x9187D2ceF1e74640b5DfDbEC708239B60f9267B3` |

- Policy WASM SHA-256 `3a4c94323f3bb281e1762348d91347f46d79406ac02a265b5db4f0dd441629cc`; rail `69099554404515faed9d8bd2185731200ffc9e64f530efc5fed51c9f06fa6f1b`. Built with `stellar contract build --optimize`.
- Admin `GCEKZQERKKLQHZI7VWPNLVMYXTHBVQSQC5BXDCFOFJAAUSHRVYZ4TLLC`, operator `GBRCAVGDBVUWYWS6GWMZP62XZ5UNXB575VYRRJUTY6JYMSSKST6KRA6H`, single key, 1-of-1. Not a quorum demonstration.
- Policy epoch `b0512c13ea7ffcd4dc8c439d627f01c6b08e1195d94ff6417926cc07f66c65cf`, rail salt `218d694dc6e336ceedfa3288c015e02ea0b7e305619580b6397b0a3f852ce569`.
- Inputs, intents, CCTP messages and attestations: `cctp-live.json`. Sepolia deploy journal: `sepolia-journal.jsonl`.
- `SOURCE_*_B32` were checked against a real Stellar testnet burn message before the vault deploy.

## Proved

1. Stellar to Sepolia, 1 USDC: approve, reserve, dispatch, Circle attestation, `receiveCctp`, `execute` (Applied), beneficiary `withdraw`.
2. Stellar to Sepolia, 2 USDC: same path, `execute` rejected for capacity (reference capacity is 1 USDC), claim `RECOVERABLE`, `reclaim` paid the beneficiary.
3. Sepolia to Stellar, 2 USDC: burn with forwarder hook, attestation, `mint_and_forward` into the treasury contract (balance 2 to 4 USDC).

## Refused (simulation or `eth_call`, nothing submitted)

| Attempt | Result |
|---|---|
| reserve without approval | contract error 8 (Approval) |
| reserve to unlisted beneficiary | contract error 10 (Recipient) |
| approved 4 USDC, per-intent limit 3 | contract error 7 (Budget) |
| reserve by outsider as operator | contract error 1 (Auth) |
| replay `receiveCctp` | vault error 9 (replay) |
| second `reclaim` | vault error 13 (state) |
| replay `mint_and_forward` | contract error 6908 |

## Stellar transactions

| Step | Transaction | Ledger/block |
|---|---|---|
| swap XLM to USDC (orb-op) | [`9f9331289121173b569465b555ff0026ea0d6d57fff441fa0b29f639d8b534d7`](https://stellar.expert/explorer/testnet/tx/9f9331289121173b569465b555ff0026ea0d6d57fff441fa0b29f639d8b534d7) | 6399511 |
| policy wasm upload | [`2af15041740eb4ad7eeb81cb0b2120261e1b1c17bd14b33cc674e11b7dcd2df2`](https://stellar.expert/explorer/testnet/tx/2af15041740eb4ad7eeb81cb0b2120261e1b1c17bd14b33cc674e11b7dcd2df2) | 6399529 |
| policy deploy | [`f29eb7a9e65b4d4cf1d8985c1ae8866c9b8bed5ec57b71c9d4a61693e2ee88f1`](https://stellar.expert/explorer/testnet/tx/f29eb7a9e65b4d4cf1d8985c1ae8866c9b8bed5ec57b71c9d4a61693e2ee88f1) | 6399530 |
| rail wasm upload | [`7113591e9159d092184f5d4abcac13963e13240062893d0bd1284b2d032ad63a`](https://stellar.expert/explorer/testnet/tx/7113591e9159d092184f5d4abcac13963e13240062893d0bd1284b2d032ad63a) | 6399553 |
| rail deploy | [`69692512a9fff4b6d86b671a12d711384d0ac370d9171ba132bd0e8a54995034`](https://stellar.expert/explorer/testnet/tx/69692512a9fff4b6d86b671a12d711384d0ac370d9171ba132bd0e8a54995034) | 6399556 |
| activate policy v1 | [`bbd56d39d7416bfe454ec5e53bc5ed7a80bc7e877bf0a23e7dd65c7fcb627de2`](https://stellar.expert/explorer/testnet/tx/bbd56d39d7416bfe454ec5e53bc5ed7a80bc7e877bf0a23e7dd65c7fcb627de2) | 6399563 |
| fund treasury 5 USDC | [`bfd0797e170a31491a8c3fdc4418ffad5de52b5c459577cb82951c8e900e16cf`](https://stellar.expert/explorer/testnet/tx/bfd0797e170a31491a8c3fdc4418ffad5de52b5c459577cb82951c8e900e16cf) | 6399565 |
| approve A | [`823c913e3afbaaa7929587bb2295359f60e4d2782f179232164496481f36ea70`](https://stellar.expert/explorer/testnet/tx/823c913e3afbaaa7929587bb2295359f60e4d2782f179232164496481f36ea70) | 6399573 |
| reserve A | [`7d4991ff1fe78e50cb1977ef1de1cb55e19f398dbf18ec9b6e278f7dc4b23c4a`](https://stellar.expert/explorer/testnet/tx/7d4991ff1fe78e50cb1977ef1de1cb55e19f398dbf18ec9b6e278f7dc4b23c4a) | 6399575 |
| dispatch A | [`f72160cfbf26c3e16d2bb90a93611fcf14852eb3b165f9088c09f3af8efdccc0`](https://stellar.expert/explorer/testnet/tx/f72160cfbf26c3e16d2bb90a93611fcf14852eb3b165f9088c09f3af8efdccc0) | 6399577 |
| approve B | [`d42a712608a454f3b70546aed709a09baf8e1011f972a7d543121e3a227f127d`](https://stellar.expert/explorer/testnet/tx/d42a712608a454f3b70546aed709a09baf8e1011f972a7d543121e3a227f127d) | 6399579 |
| reserve B | [`65817aee97c2dfd9300f8da6e19335812c4d972476a21113310a9b5fd9fd628b`](https://stellar.expert/explorer/testnet/tx/65817aee97c2dfd9300f8da6e19335812c4d972476a21113310a9b5fd9fd628b) | 6399581 |
| dispatch B | [`00e680feed2771af52fb7a988ccaba505ae905857c0db9c9c7774c396c9ab1cf`](https://stellar.expert/explorer/testnet/tx/00e680feed2771af52fb7a988ccaba505ae905857c0db9c9c7774c396c9ab1cf) | 6399583 |
| inbound mint_and_forward | [`8156acc6f7af8a36c8677ea6b8c52f63b63d68635f0e6630ab5128e055861e0b`](https://stellar.expert/explorer/testnet/tx/8156acc6f7af8a36c8677ea6b8c52f63b63d68635f0e6630ab5128e055861e0b) | 6399849 |

## Sepolia transactions

| Step | Transaction | Ledger/block |
|---|---|---|
| deploy ReferenceDeposit | [`0xd17057a42a017278d24643195c0bb918d61fc3f422d5f8196ccf2f7cc7688d36`](https://sepolia.etherscan.io/tx/0xd17057a42a017278d24643195c0bb918d61fc3f422d5f8196ccf2f7cc7688d36) | 12395677 |
| deploy OrbitraVault | [`0xcfdac94441ac34826f06a00c97baabd8079bad1eab4d2a348d48cc86f9144a6e`](https://sepolia.etherscan.io/tx/0xcfdac94441ac34826f06a00c97baabd8079bad1eab4d2a348d48cc86f9144a6e) | 12395678 |
| receiveA | [`0x779e4edd59d851a2e0fa83ad07c7f978298c7769c3cec425157168e3e03f131b`](https://sepolia.etherscan.io/tx/0x779e4edd59d851a2e0fa83ad07c7f978298c7769c3cec425157168e3e03f131b) | 12395696 |
| receiveB | [`0x0f0ab2161327bc0940e1b09673ffe3e2d377aca2e0a22b19c3f4f3c38d349287`](https://sepolia.etherscan.io/tx/0x0f0ab2161327bc0940e1b09673ffe3e2d377aca2e0a22b19c3f4f3c38d349287) | 12395697 |
| executeA | [`0xa1b83993774041cd782b50449e9d94d47e081651f39f68630e539eb8aa0085c2`](https://sepolia.etherscan.io/tx/0xa1b83993774041cd782b50449e9d94d47e081651f39f68630e539eb8aa0085c2) | 12395698 |
| withdrawA | [`0x581d0067244036efbfa396f6ad3ae3a63468ed5bc8153fb45e7b43be5e43f803`](https://sepolia.etherscan.io/tx/0x581d0067244036efbfa396f6ad3ae3a63468ed5bc8153fb45e7b43be5e43f803) | 12395700 |
| executeB | [`0xdeec5e099fb89048304789e7fcba0ecbafd81afadc23961176fd698aa0d55760`](https://sepolia.etherscan.io/tx/0xdeec5e099fb89048304789e7fcba0ecbafd81afadc23961176fd698aa0d55760) | 12395701 |
| reclaimB | [`0x541e4ea190d22f170db0053ca8b437da880705093777dfc4cc5ca39a4f1874bd`](https://sepolia.etherscan.io/tx/0x541e4ea190d22f170db0053ca8b437da880705093777dfc4cc5ca39a4f1874bd) | 12395702 |
| sepolia-approve | [`0xf47f0c151dbfd0ce9bf7b77888b8ca28600967b25bab03f3d9ba5c2c75c1f174`](https://sepolia.etherscan.io/tx/0xf47f0c151dbfd0ce9bf7b77888b8ca28600967b25bab03f3d9ba5c2c75c1f174) | 12395705 |
| sepolia-burn | [`0x50bb4e6dd35d4a90cc9edc350b7918c9a28fb10a0e92eae03724344fdc200d19`](https://sepolia.etherscan.io/tx/0x50bb4e6dd35d4a90cc9edc350b7918c9a28fb10a0e92eae03724344fdc200d19) | 12395706 |

## Not proved

- The API, indexer and web app were not in this run; contracts were driven by CLI. `config/testnet.manifest.json` still names the earlier deployment.
- LayerZero and Axelar routes, fast finality, a non-zero CCTP fee, the 24h timeout reclaim, pause during flight.
