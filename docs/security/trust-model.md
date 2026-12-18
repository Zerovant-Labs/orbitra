# Trust model

Orbitra treats browser requests, server API projections, and unfinalized RPC reads as untrusted until matched against finalized on-chain proofs.

## Prerequisites

- Wallet owners control isolated testnet keys.
- Backend API identity cannot move treasury funds.

## Worked example

- **Source authority**: Only Soroban `treasury-policy` consumes a nonce and releases funds on-chain.
- **Destination custody**: `OrbitraVault.sol` has no admin sweep, no proxy upgrade, and pays only `ReferenceDeposit` or the immutable `beneficiary`.
- **External providers**: Circle attesters, LayerZero DVNs/executor, and Axelar Amplifier/ITS Hub remain explicit external trust assumptions.

## Expected result

Database or web compromise cannot forge a contract debit or redirect a funded claim.

## Failure path

Conflicting finalized proofs halt new spends (`RECONCILIATION_REQUIRED`) and require manual investigation.

## Related evidence

No published testnet proof yet. See `/security`.
