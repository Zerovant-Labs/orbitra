# Limitations

Orbitra is an unaudited hackathon prototype targeting public testnets with valueless test assets only.

## Prerequisites

- Review these boundaries before connecting any test wallet.

## Worked example

1. **No independent audit**: Contracts and services have not undergone third-party security auditing.
2. **Conditional recovery only**: Only outbound Circle CCTP transfers with `REFERENCE_DEPOSIT` create reclaimable claims inside `OrbitraVault`. Standard `TRANSFER` routes (inbound CCTP, OFT `ORBLZ`, ITS `ORBAX`) do not have destination vault reclaim.
3. **No generalized reversal**: A beneficiary reclaim cannot undo a completed bridge burn/mint.
4. **No mainnet or fiat support**: Mainnet binaries, arbitrary custody, and dollar-pegged guarantees are excluded.
5. **R4 features are not released**: only a `TreasuryPolicy` contract is on testnet, with no feature-level live proof and no independent review. Inbound payments and settlement plan legs have no chain observer. Corridor and protocol qualification are blocked. Webhook delivery has no external proof.

## Expected result

Evaluators and users verify every transaction parameter in their wallet before signing.

## Failure path

Sending real funds or trusting unverified explorer URLs violates prototype terms.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
