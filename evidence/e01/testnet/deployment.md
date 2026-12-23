# Testnet deployment journal, 2026-12-23T06:07Z

Stellar testnet. Source commit 8a8d32a. Stellar CLI 30.1.0. Script: scripts/testnet/stellar-verify.sh, raw output in stellar-verify.log.

## TreasuryPolicy

- Contract: `CAMUPS6RILZ4FQMCZUACSPMG53VNWQNM4B7SRF4ZGMMOF6B72EAXK5LH`
- Optimized WASM SHA-256: `4c321196433fe3b44d36094751b373800c64ba836ebaddde777c13df8c185985` (fetched from chain, matches)
- Epoch: `ea46b36afc442dcb3d4a28dd1cba99158b105c556850a67a3b5cd9f6d60eb88b`
- Admin: `GCEKZQERKKLQHZI7VWPNLVMYXTHBVQSQC5BXDCFOFJAAUSHRVYZ4TLLC`
- Operator: `GBRCAVGDBVUWYWS6GWMZP62XZ5UNXB575VYRRJUTY6JYMSSKST6KRA6H`
- Outsider: `GD2Y7RXH7AC3MCWRYV32APS6RV5JBPOEP2LWY3YP2FCC3WLCEMN3FRBI`
- CCTP slot: `CAXGB5F5C5ZEL4OIOURSSOHT4K6WOQG2ZNF2KBUQPM6GK6F5V76TENYY`, reserved, nothing deployed

| Step | Result | Transaction |
|---|---|---|
| deploy | confirmed | b667b9284a87ec667a9434cec2d7bb5c714b9c935aeda1d81d96e35ae79ba380 |
| pin_wasm | confirmed | 6114f73107a9d1a5101137b4251d7572aacc3a222e547a0773e63ab8bc74fdd5 |
| admin set_pause true | confirmed | eefb4c5e2f0baa39ae4ac2ea1476387562f855ae35374a719c09775abe6c47f3 |
| admin set_pause false | confirmed | 7476efaca77e5ad4692be9a153a15cee6c4b2d2d61f0e3573010ff2c07b9dabe |
| outsider set_pause | refused at simulation, contract error 1 | none |

Single admin key, 1-of-1. Not a quorum demonstration.

## Sepolia

Deployer `0x06408059F448f2d12Ad66e95E17d1411C34be296`, balance 0 at this time. Later the same day it was funded and used: see [cctp-live.md](cctp-live.md).

## Skipped

Upgrade and rollback (no second compatible policy WASM), rail contracts (each binds to a Sepolia counterpart), activation, any transfer. No gate changes state.
