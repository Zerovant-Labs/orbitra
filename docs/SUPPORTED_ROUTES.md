# Supported Routes

Tallyrail currently supports four directional testnet routes between Stellar Testnet and Ethereum Sepolia. All assets are test assets. Nothing here is mainnet or audited.

## Read this first

- **Only Circle CCTP V2 carries USDC.** LayerZero moves the test token `ORBLZ`; Axelar moves the test token `ORBAX`. They do not transfer USDC.
- **Only one route is bidirectional in the sense of USDC:** CCTP, as two separate routes (one per direction). LayerZero and Axelar are Stellar -> Sepolia only.
- **Outbound and inbound are different products.** Outbound routes are policy-controlled by the Soroban `TreasuryPolicy` contract. Inbound CCTP is assisted funding signed by a Sepolia EOA and never consumes source treasury budget counters.
- **Recovery exists on exactly one route:** outbound CCTP with action `REFERENCE_DEPOSIT`.
- **A live reference deposit pays only a linked wallet.** The API requires the beneficiary to be a Sepolia wallet the organization linked by SIWE, at quote, intent, approval, reservation and dispatch (`7f512ba`). The contract checks only the policy allow list. No testnet run of this rule is recorded.

## Route matrix

| Route ID | Direction | Provider | Asset | Operation | Policy enforcement | Recovery | Manifest status |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `cctp-stellar-sepolia-usdc-v1` | Stellar Testnet (domain `27`) -> Sepolia (domain `0`) | Circle CCTP V2 | USDC (7 decimals on Stellar, 6 on Sepolia) | `TRANSFER_AND_ACTION` (`OrbitraVault` + `ReferenceDeposit`) | Yes, on-chain in `TreasuryPolicy` (route id `1`) | Yes: beneficiary retry or reclaim | `LIVE_VERIFIED`, enabled |
| `cctp-sepolia-stellar-usdc-v1` | Sepolia (domain `0`) -> Stellar Testnet (domain `27`) | Circle CCTP V2 | USDC | `TRANSFER` (burn, attest, `mint_and_forward`) | No. Assisted funding, EOA-signed; admin funding approval is a separate single-use digest | None | `LIVE_VERIFIED`, enabled |
| `oft-stellar-sepolia-orblz-v1` | Stellar (EID `40600`) -> Sepolia (EID `40161`) | LayerZero V2 OFT | `ORBLZ` test token | `TRANSFER` (lock on Stellar, mint remote OFT) | Yes (route id `3`) | None | `LIVE_VERIFIED`, enabled |
| `its-stellar-sepolia-orbax-v1` | `stellar-2026-q1-2` -> `ethereum-sepolia` | Axelar ITS | `ORBAX` test token | `TRANSFER` (burn on Stellar, mint on Sepolia) | Yes (route id `4`) | None | `LIVE_VERIFIED`, enabled |

Per-route detail:

| Route ID | Source execution | Destination settlement | Precision / limits |
| :--- | :--- | :--- | :--- |
| `cctp-stellar-sepolia-usdc-v1` | Operator-signed `TreasuryPolicy.dispatch` calls `RailCctp.burn` after approvals and reservation | `OrbitraVault.receiveCctp` verifies the Circle attestation and funds a claim; beneficiary calls `execute` to deposit into `ReferenceDeposit` | `gross % 10 == 0` (7 -> 6 decimals; dust rejected); frozen spec max `20000000` atomic |
| `cctp-sepolia-stellar-usdc-v1` | Sepolia EOA burn via CCTP V2 (Standard or Fast Transfer) | Circle attestation via Iris, then Stellar `mint_and_forward` | Frozen spec max `3000000` atomic |
| `oft-stellar-sepolia-orblz-v1` | `TreasuryPolicy.dispatch` calls `RailLayerzero.send_oft`; `DEFAULT_LZ_RECEIVE_GAS = 800_000` | LayerZero Executor calls `lzReceive` on `OrbitraTestOFT` | 7 -> 6 decimals, `gross % 10 == 0`; `1000000` Stellar atomic mints `100000` |
| `its-stellar-sepolia-orbax-v1` | `TreasuryPolicy.dispatch` calls `RailAxelar.send_its` | Axelar Hub two-hop relay, then ITS mint on Sepolia `InterchainToken` | 6 -> 6 decimals; frozen spec max `1000000` atomic |

Each policy governs one source asset, so the `routes` list of a policy only makes sense for routes that carry that asset (a USDC policy covers the CCTP outbound route; an `ORBLZ` or `ORBAX` policy would be a separate policy version on the contract's asset rule). Route id `2` (inbound CCTP) exists as an enum value but outbound intent validation rejects it: inbound is never policy-spent.

## What "verified" means here

`LIVE_VERIFIED` means a real testnet transaction exercised the route, recorded in `evidence/lead/live/L01..L08.json` and `config/testnet.r2.1.manifest.json`. It is not an audit and not a performance or uptime claim.

### Evidence

- **CCTP inbound (`L02`):** Sepolia burn [`0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e`](https://sepolia.etherscan.io/tx/0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e) -> `mint_and_forward` [`3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc`](https://stellar.expert/explorer/testnet/tx/3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc). Fast burn [`0x880219d93b6e2f02b3ea83417363349d2df709a2ed7c1b25775e951e34105148`](https://sepolia.etherscan.io/tx/0x880219d93b6e2f02b3ea83417363349d2df709a2ed7c1b25775e951e34105148) -> [`4f3db6847737caf30be3cddeea7683cfe9f79cd162590cef6da96a4501d51763`](https://stellar.expert/explorer/testnet/tx/4f3db6847737caf30be3cddeea7683cfe9f79cd162590cef6da96a4501d51763).
- **CCTP outbound completed (`L03`, `1.0000000 USDC`):** dispatch [`fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a`](https://stellar.expert/explorer/testnet/tx/fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a) -> `receiveCctp` [`0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e`](https://sepolia.etherscan.io/tx/0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e) -> `execute` [`0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1`](https://sepolia.etherscan.io/tx/0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1) -> `withdraw` [`0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f`](https://sepolia.etherscan.io/tx/0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f).
- **CCTP outbound reclaimed (`L04`, `2.0000000 USDC`):** dispatch [`dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7`](https://stellar.expert/explorer/testnet/tx/dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7) -> `receiveCctp` [`0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf`](https://sepolia.etherscan.io/tx/0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf) -> `execute` rejected [`0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832`](https://sepolia.etherscan.io/tx/0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832) -> `reclaim` [`0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc`](https://sepolia.etherscan.io/tx/0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc).
- **LayerZero OFT (`L06`, `0.1000000 ORBLZ` = `1000000` atomic -> `100000` minted):** dispatch [`8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28`](https://stellar.expert/explorer/testnet/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28) ([LayerZero Scan `DELIVERED`](https://testnet.layerzeroscan.com/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28)) -> Executor `lzReceive` [`0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8`](https://sepolia.etherscan.io/tx/0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8).
- **Axelar ITS (`L07`, `1.000000 ORBAX` burned -> `1000000` minted):** dispatch [`a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8`](https://stellar.expert/explorer/testnet/tx/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8) ([Axelarscan](https://testnet.axelarscan.io/gmp/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8)) -> Sepolia mint [`0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3`](https://sepolia.etherscan.io/tx/0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3).

## Current revision (after R2.1)

The `LIVE_VERIFIED` status above and `config/testnet.r2.1.manifest.json` refer to the R2.1 contracts, which the public site uses. `config/testnet.manifest.json` names a newer set ([addresses](reference/contract-addresses.md)). Testnet runs recorded after R2.1, none with a browser extension wallet and none of them on the public site:

- **CCTP, both directions, by CLI** (2026-12-23, source `5567fe0`, contracts of that run): [record](../evidence/e01/testnet/cctp-live.md).
- **CCTP from the web app** (2026-12-23 to 2026-12-25) with the previous `RailCctp`: [record](testing/web-verification.md).
- **CCTP on the current `RailCctp`:** one 1 USDC outbound transfer by CLI, [dispatch](https://stellar.expert/explorer/testnet/tx/a2c58c55ea74dac9bc862de4889937c3ab618e5b10c1fe0be7bf44188f5db9d1). No web run through this rail is recorded.
- **LayerZero from the web app** (2026-12-25 and 2026-12-26, local instance): 10 atomic ORBLZ reached `COMPLETED`; [dispatch](https://stellar.expert/explorer/testnet/tx/8cd281aa87be33e20542072b51796839d8c7722480851f0eb4c99d0429a48087), [delivery](https://sepolia.etherscan.io/tx/0x267973ddd34bae2f7b766187f72aae541dbc61011a73c5c65426ac964bb8b82a).
- **Axelar from the web app** (same run): 1 atomic ORBAX reached `COMPLETED`; [dispatch](https://stellar.expert/explorer/testnet/tx/59248f05d0acddb1214c7f10ac272baad4a5e050bf2e1820ce2765afea156d52), [delivery](https://sepolia.etherscan.io/tx/0x535c79caeaec0a6316e524668b3a1312a6472f46ce8dc951d1656fa0ea0361bc). Another Axelar intent was delivered but stays `RECONCILIATION_REQUIRED` ([record](testing/web-verification.md#layerzero-and-axelar-in-the-web-app-2026-12-25-and-2026-12-26-utc)).

On `main`, CCTP and OFT outbound minimums are signed in 6-decimal message units and a changed preparation digest is refused (`AUD-29`, `AUD-30`; [dispositions](LIMITATIONS.md#5-audit-finding-dispositions)). The inbound CCTP quote minimum is in 7-decimal Stellar units (`e4b2096`). The CLI run did not exercise this API code; none of it is proven on a deployed instance.

## Known documentation inconsistency

`spec/route-matrix.yaml` is the frozen planning-time spec and still lists `evidence: DOC_VERIFIED` (CCTP routes) or `UNVERIFIED` (LayerZero, Axelar) with `enabled: false`. The runtime source of truth is `config/testnet.manifest.json` (`routesEnabled` lists all four routes) together with `evidence/lead/live/`, which record `LIVE_VERIFIED`. Treat the frozen spec as the pre-deployment contract (addresses, decimals, limits) and the manifest plus evidence as current status. Aligning the spec file is outside the scope of this documentation change.

## Not supported

Mainnet, exact-output quotes, automatic provider fallback, arbitrary destination actions, LayerZero or Axelar USDC, Sepolia -> Stellar via LayerZero or Axelar, and recovery on any route other than outbound CCTP `REFERENCE_DEPOSIT`.

See also: [SETTLEMENT.md](SETTLEMENT.md), [RECOVERY.md](RECOVERY.md), [LIMITATIONS.md](LIMITATIONS.md).
