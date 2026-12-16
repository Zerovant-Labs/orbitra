# Axelar ITS Integration

Orbitra settles `ORBAX` cross-chain transfers through Axelar Interchain Token Service (ITS) using a canonical interchain token registration.

## Route Specification

| Field | Value |
| --- | --- |
| Route ID | `its-stellar-sepolia-orbax-v1` |
| Token | `ORBAX` |
| Token Model | Canonical Interchain Token |
| Source Chain | `stellar-2026-q1-2` |
| Destination Chain | `ethereum-sepolia` |

## Settlement Flow

1. Client submits an intent for `its-stellar-sepolia-orbax-v1` with a canonical string decimal amount and an `Idempotency-Key` header.
2. Orbitra runs policy checks and fails closed (`403` or `409`) on unauthorized requests or conflicting idempotency keys.
3. Source `ORBAX` tokens dispatch through Axelar ITS from `stellar-2026-q1-2`.
4. Once Axelar verification completes, the destination token contract credits the beneficiary on `ethereum-sepolia`.

## Recovery and Guarantees

- **Immediate retry**: The beneficiary can trigger `retry` immediately if Axelar message approval is ready and destination execution stalls.
- **Timelocked reclaim**: The origin sender can call `reclaim` only after the `86400s` (24h) timelock elapses.
- **Mutual exclusion**: Completed settlement blocks `reclaim`, and completed `reclaim` blocks `retry` or settlement.

## Validation, Polling, and Modes

- Amounts must be canonical decimal strings rather than floating-point numbers.
- Clients can track completion with SDK `pollIntent` (`5s` -> `30s` backoff, `1800s` max).
- `ORBITRA_MODE=LOCAL` simulates `stellar-2026-q1-2 -> ethereum-sepolia` execution locally.
- `ORBITRA_MODE=TESTNET` connects to testnet Axelar ITS infrastructure and requires gates `B01-B04` and `G2-G4`.
