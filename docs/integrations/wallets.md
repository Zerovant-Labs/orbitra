# Wallets and signing

Tallyrail uses single-key Stellar G accounts for primary authentication and EIP-1193 Sepolia EOAs for destination actions and assisted inbound funding.

## Prerequisites

- No seed import, multisig wallet abstraction, M-accounts, or server-side transaction signers.
- Challenge digests expire in 120 seconds and are consumed once via `SEP-10` or `SIWE` (chain `11155111`).

## Worked example

1. Request `POST /api/v1/auth/challenge` and sign off-chain challenge in wallet.
2. Verify `Prepared` network, contract, method, recipient, gross, minimum, fee ceiling, and deadline before confirming in wallet.
3. Submit resulting transaction hash via `POST /api/v1/intents/{intentId}/submit`.

## Expected result

Switching accounts or networks during preparation immediately discards unsigned state and relocks sensitive controls.

## Failure path

Declining a wallet signature preserves `PREPARED` until expiry or void without claiming submission failure or success prematurely.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
