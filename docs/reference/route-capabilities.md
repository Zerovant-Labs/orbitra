# Route capabilities

All four directed routes in `spec/route-matrix.yaml` start disabled (`available: false`) in `ORBITRA_MODE=LOCAL` unless enabled via `ORBITRA_LIVE_VERIFIED_ROUTES`. In the verified Stellar Testnet and Ethereum Sepolia release configuration (`ORBITRA_MODE=TESTNET`), all four routes are live-verified (`LIVE_VERIFIED`).

## Prerequisites

- Check `GET /api/v1/routes` and verify both `available === true` and `evidence === "LIVE_VERIFIED"` before treating a route as operational.
- Ensure `ORBITRA_LIVE_VERIFIED_ROUTES` lists the verified route IDs and the runtime binds the deployed addresses in `config/testnet.manifest.json`.

## Worked example

The addresses below are the R2.1 set. The set the app is configured with now is in [contract addresses](contract-addresses.md).

- `cctp-stellar-sepolia-usdc-v1`: `TRANSFER_AND_ACTION`, `7 -> 6`, min `10`, max `20000000`, `LIVE_VERIFIED` (`TreasuryPolicy` `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ` + `RailCctp` `CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T` -> Sepolia `OrbitraVault` `0x1324eE360C5e0B18fc793DE9712F3266447Da7BA` and `ReferenceDeposit` `0x2A4951dec50691aCe423b828eDeA7bb190838F7d`).
- `cctp-sepolia-stellar-usdc-v1`: `TRANSFER`, `6 -> 7`, min `1`, max `3000000`, `LIVE_VERIFIED` (Sepolia CCTP V2 -> Stellar Testnet `TreasuryPolicy` `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`).
- `oft-stellar-sepolia-orblz-v1`: `TRANSFER`, `7 -> 6`, min `10`, max `10000000`, `LIVE_VERIFIED` (shared `TreasuryPolicy` `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ` + `RailLayerzero` `CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR` + `ORBLZ` SAC `CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO` -> Sepolia `OrbitraTestOFT` `0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342`; live proof `L06` sent `1000000` atomic = `0.1000000 ORBLZ` and minted `100000` atomic on Sepolia with `DEFAULT_LZ_RECEIVE_GAS=800_000`).
- `its-stellar-sepolia-orbax-v1`: `TRANSFER`, `6 -> 6`, min `1`, max `1000000`, `LIVE_VERIFIED` (shared `TreasuryPolicy` `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ` + `RailAxelar` `CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE` + `ORBAX` ITS `CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4` (`tokenId` `0x665fee1f4ee6f3ddfe9ac78dd75886d1e4b48b066698602295e10dfbfe5e144c`) -> Sepolia `ORBAX` `InterchainToken` `0xd1b6312217c8ce503be60a067a3b70a663941d8a`).

## Expected result

Clients surface exact capability badges (`Documented`, `Unverified`, `Live testnet proof`, `Unsupported`) without overclaiming readiness. Routes omitted from `ORBITRA_LIVE_VERIFIED_ROUTES` remain disabled.

## Failure path

Attempting to route an unsupported asset or direction returns `422 UNSUPPORTED_ROUTE`. Disabled routes fail closed on quote and dispatch.

## Related evidence

See `docs/reference/contract-addresses.md`, `docs/reference/release-evidence.md`, and `config/testnet.r2.1.manifest.json` for deployed Stellar Testnet and Ethereum Sepolia contract addresses and `L01`-`L08` verification records.
