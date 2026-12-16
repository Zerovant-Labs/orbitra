# LayerZero V2 OFT Integration

Orbitra routes `ORBLZ` transfers between Stellar Testnet and Ethereum Sepolia using LayerZero V2 Omnichain Fungible Token (OFT) contracts.

## Route Specification

| Field | Value |
| --- | --- |
| Route ID | `oft-stellar-sepolia-orblz-v1` |
| Token | `ORBLZ` |
| Stellar Endpoint ID | `40600` |
| Ethereum Sepolia Endpoint ID | `40161` |

## Lockbox and Supply Invariant

This route enforces a lock-and-mint model with zero unbacked minting:

- `ORBLZ` tokens lock on Stellar Testnet (Endpoint ID `40600`) prior to remote delivery.
- The remote OFT contract on Ethereum Sepolia (Endpoint ID `40161`) mints only against verified lock messages from `40600`.
- Returning `ORBLZ` burns the remote OFT balance on `40161` and releases locked reserves on `40600`.

Total circulating supply across both chains never exceeds the locked reserve on Stellar.

## Input Requirements

- Submit `amount` as a canonical string decimal (for example, `"50.0000000"`).
- Supply an `Idempotency-Key` header on creation; reusing a key with changed parameters returns `409`.
- Policy failures or unauthorized actors fail closed with `403`.

## Recovery and Mode Behavior

- **Immediate retry**: The beneficiary can trigger `retry` immediately if LayerZero verification completes and destination execution stalls.
- **Timelocked reclaim**: The origin sender can invoke `reclaim` only after the `86400s` (24h) timelock expires.
- **Mutual exclusion**: Settlement and `reclaim` are mutually exclusive; conflicting state requests fail with `409`.
- `ORBITRA_MODE=LOCAL`: Simulates endpoint `40600` <-> `40161` messaging locally.
- `ORBITRA_MODE=TESTNET`: Uses live LayerZero V2 endpoints `40600` and `40161` after `B01-B04` and `G2-G4` gates pass.
