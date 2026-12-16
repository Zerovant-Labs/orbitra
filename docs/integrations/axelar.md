# Axelar ITS

Axelar Interchain Token Service (ITS) transfers valueless 6-decimal `ORBAX` from `stellar-2026-q1-2` to `ethereum-sepolia`.

## Prerequisites

- Native interchain token manager type `0` with `100000000` initial subunits and deterministic salt `SHA-256("ORBITRA/ITS/1" + epoch)`.
- `is_trusted_chain("ethereum-sepolia")` verified with exact casing.

## Worked example

Calling `interchain_transfer` burns `1000000` `ORBAX` on Stellar and pays operator XLM GasToken; destination Hub execution mints `1000000` `ORBAX` on Sepolia.

## Expected result

Deduplication uses source chain, gateway message ID, and destination command ID plus actual ERC-20 balance delta.

## Failure path

A gateway approval without ITS token mint stays pending; unexpected token managers or stale chain registries disable the route immediately.

## Related evidence

No published testnet proof yet. External Axelarscan links are omitted pending Blocker B03.
