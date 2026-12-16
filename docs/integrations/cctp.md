# Circle CCTP Integration

Orbitra settles USDC between Stellar Testnet and Ethereum Sepolia using Circle Cross-Chain Transfer Protocol (CCTP).

## Supported Routes

| Route ID | Source | Destination | Asset |
| --- | --- | --- | --- |
| `cctp-stellar-sepolia-usdc-v1` | Stellar Testnet | Ethereum Sepolia | USDC |
| `cctp-sepolia-stellar-usdc-v1` | Ethereum Sepolia | Stellar Testnet | USDC |

## Decimal Conversion and Dust Rules

Stellar represents USDC with 7 decimal places, while Ethereum Sepolia USDC uses 6 decimal places. Converting 7-decimal amounts to 6-decimal amounts drops sub-micro dust below `0.000001`.

To keep cross-chain accounting exact, Orbitra requires Stellar-origin gross amounts to satisfy:

```text
gross % 10 == 0
```

Examples using canonical string decimal amounts:

- Valid (`cctp-stellar-sepolia-usdc-v1`): `"100.1234560"` (7th decimal digit is `0`)
- Rejected (`cctp-stellar-sepolia-usdc-v1`): `"100.1234567"` (sub-micro dust fails validation with HTTP `400`)
- Return path (`cctp-sepolia-stellar-usdc-v1`): 6-decimal Sepolia amounts scale to 7 decimals with a trailing `0`, satisfying `gross % 10 == 0` automatically.

## Settlement and Recovery

On Ethereum Sepolia, CCTP settlement and recovery track through `OrbitraVault` and `ReferenceDeposit` records.

- **Immediate retry**: The beneficiary can trigger `retry` immediately if CCTP attestation is ready and destination execution stalls.
- **Timelocked reclaim**: The origin sender can invoke `reclaim` only after the `86400s` (24h) timelock expires.
- **Mutual exclusion**: `OrbitraVault` and `ReferenceDeposit` enforce mutual exclusion so an intent cannot both settle and reclaim.

## Operational Scope

- Supported networks: Stellar Testnet and Ethereum Sepolia.
- `ORBITRA_MODE=LOCAL` simulates CCTP transfers locally without live Circle attestations.
- `ORBITRA_MODE=TESTNET` connects to testnet CCTP contracts and requires gates `B01-B04` and `G2-G4`.
