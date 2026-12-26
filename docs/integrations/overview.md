# Integrations overview

Tallyrail supports four explicitly pinned directed routes between `stellar:testnet` and `eip155:11155111`.

## Prerequisites

- Route activation requires matching deployment manifest checksums, verified peer contracts, and passing live proofs.
- Automatic provider fallback after source submission is forbidden.

## Worked example

| Route ID | Provider | Asset | Operation | Status |
|---|---|---|---|---|
| `cctp-stellar-sepolia-usdc-v1` | CCTP_V2 | Test USDC | `TRANSFER_AND_ACTION` | Documented / Unavailable |
| `cctp-sepolia-stellar-usdc-v1` | CCTP_V2 | Test USDC | `TRANSFER` | Documented / Unavailable |
| `oft-stellar-sepolia-orblz-v1` | LZ_OFT_V2 | ORBLZ | `TRANSFER` | Unverified / Unavailable |
| `its-stellar-sepolia-orbax-v1` | AXELAR_ITS | ORBAX | `TRANSFER` | Unverified / Unavailable |

## Expected result

Requests targeting disabled routes fail closed with `422 UNSUPPORTED_ROUTE`.

## Failure path

Mainnet routes, USDT0, exact-output quotes, and arbitrary GMP calls are unsupported in H.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
