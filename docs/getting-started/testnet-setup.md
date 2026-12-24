# Testnet setup

Testnet deployment requires operator-approved accounts, pinned contract manifests, and non-fixture configuration.

## Prerequisites

- Stellar Testnet (`stellar:testnet`) with passphrase `Test SDF Network ; September 2015`.
- Ethereum Sepolia (`eip155:11155111`) with dual verified RPC URLs.
- Valueless test assets only: testnet USDC, `ORBLZ`, `ORBAX`, test XLM, and Sepolia ETH.

## Worked example

1. Validate manifest schema against `config/testnet.schema.json`.
2. Verify `epoch`, `specDigest`, and `ORBITRA_MODE=TESTNET`.
3. Confirm single-key Stellar G accounts (Freighter/Varial) and EIP-1193 Sepolia EOAs.

## Expected result

Startup fails closed if any required RPC, epoch, or checksum mismatches the reviewed manifest.

## Failure path

A Stellar testnet reset invalidates the current deployment `epoch` and requires fresh contract deployment and manifest signing; no automatic replay occurs.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
