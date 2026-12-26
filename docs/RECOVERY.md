# Recovery

Tallyrail recovery is narrow and exact. It applies only to funds that actually arrived in Tallyrail's own destination vault. It is not a bridge reversal.

## Scope: which routes support recovery

| Route | Recovery |
| :--- | :--- |
| `cctp-stellar-sepolia-usdc-v1` with action `REFERENCE_DEPOSIT` | **Yes** (`OrbitraVault` claim: retry or reclaim) |
| `cctp-sepolia-stellar-usdc-v1` | No |
| `oft-stellar-sepolia-orblz-v1` | No |
| `its-stellar-sepolia-orbax-v1` | No |

Tallyrail cannot reverse a finalized bridge transfer, recover tokens stuck inside a provider (Circle, LayerZero, Axelar), or undo a transfer that was delivered to the wrong place. Provider-level problems need provider-supported remediation and explicit operator handling. A return transfer would be a new cross-chain operation, not a reversal.

## The claim state machine (`contracts/external/settlement/OrbitraVault.sol`)

States: `ABSENT` (0), `FUNDED` (1), `RECOVERABLE` (2), `SPENT` (3), `RECLAIMED` (4).

1. **Funding.** `receiveCctp(message, attestation)` validates the CCTP message and the 92-byte `ORB1` hook (`"ORB1" + digest[32] + beneficiary[20] + referenceDeposit[20] + minimum[16]`), submits it to the Circle transmitter, and checks the actual token balance delta against the expected net. It records the claim as `FUNDED` with `beneficiary`, exact `net`, `fundedAt` and `lastAttempt = 0`. Replay is blocked by `usedNonce[nonce]` and `usedDigest[digest]`; a duplicate call reverts (see the L1 revert in [SETTLEMENT.md](SETTLEMENT.md)).
2. **Execute / retry.** `execute(digest, attempt)` may be called only by the claim's `beneficiary`, only while the claim is `FUNDED` or `RECOVERABLE`, and `attempt` must equal `lastAttempt + 1`. The vault approves `ReferenceDeposit` for exactly `net`, calls `deposit`, verifies the balance decreased by exactly `net` and the credit matches, then marks the claim `SPENT` and emits `Applied`.
3. **Capacity rejection.** If `ReferenceDeposit` reverts with `Orbitra(15)` (`Capacity`), the vault resets the allowance to zero, confirms its balance is unchanged, sets the claim to `RECOVERABLE` **immediately**, and emits `Rejected`. No funds move.
4. **Any other revert.** It bubbles up and the whole `execute` transaction reverts; the claim remains `FUNDED` and unchanged.
5. **Timelock.** A claim that stays `FUNDED` and is never executed is treated as effectively `RECOVERABLE` once `block.timestamp >= fundedAt + 86400` seconds (`RECOVERY_DELAY`).
6. **Reclaim.** `reclaim(digest)` may be called only by the `beneficiary`, only when the effective state is `RECOVERABLE`. It sets the claim to `RECLAIMED` before transferring the exact `net` to the beneficiary, verifies the received delta, and emits `Reclaimed`. A second call reverts because the state is no longer `RECOVERABLE`.

The indexer records the claim from the finalized `Rejected` event. The timeout path emits no event, so the indexer reads `claims(digest)` at the finalized block and records the claim once the vault reports it eligible.

A `RECOVERABLE` claim can be retried with `execute` (next attempt number) or reclaimed, but not both: whichever succeeds first moves the claim to `SPENT` or `RECLAIMED`, which are terminal.

## Guarantees and non-guarantees

- Exactly one winner per claim; no duplicate deposit and no duplicate payout.
- Only the bound beneficiary can act; the beneficiary is fixed in the hook that the Stellar policy approved.
- The reclaimed amount is the actual funded net (after Circle fees), not the original gross.
- Who pays: the beneficiary pays Sepolia gas for `execute` and `reclaim`.
- Not guaranteed: settlement time, provider liveness, or any recovery outside the vault.

A later run on new contracts (2026-12-23, CLI) also rejected a 2 USDC deposit and reclaimed it: [record](../evidence/e01/testnet/cctp-live.md). The 24h timeout path has no live proof. On 2026-12-24 a rejected deposit was reclaimed from the web app ([record](testing/web-verification.md)). Later that day another one (1.5 USDC, intent `9981df96`) was retried once, refused again with `Rejected(15)`, then reclaimed. That retry ran on a second API and indexer; the record does not say how it was submitted.

`ReferenceDeposit` capacity is immutable and checked per deposit, so retrying a capacity rejection cannot succeed. The app does not offer that retry when it can read the rejection from the vault ([limits](LIMITATIONS.md#4-r4-work)).

## Live example (`L04`)

`2.0000000 USDC` dispatched; the Sepolia deposit exceeded `ReferenceDeposit` capacity, so `execute` was rejected into `RECOVERABLE`, then the beneficiary reclaimed it.

- Dispatch: [`dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7`](https://stellar.expert/explorer/testnet/tx/dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7)
- `receiveCctp`: [`0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf`](https://sepolia.etherscan.io/tx/0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf)
- `execute` rejected to `RECOVERABLE`: [`0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832`](https://sepolia.etherscan.io/tx/0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832)
- `reclaim`: [`0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc`](https://sepolia.etherscan.io/tx/0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc)

## API and app surface

`GET /api/v1/intents/{intentId}/recovery` lists eligible claims and supported actions; `POST .../retry` and `POST .../reclaim` prepare the beneficiary-signed Sepolia transactions. The app exposes these on `/app/recovery`. Signing is by the beneficiary's own Sepolia wallet; Tallyrail does not hold that key. The API allows these calls for the signed-in member whose wallet proof linked the beneficiary `0x` address (migration `0034`, `linked_by`); others get `403`. Relink an address added before that migration. Actions unavailable for a route are not offered. So that a claim can be acted on, the API pays a live `REFERENCE_DEPOSIT` only to a wallet the organization linked this way (`7f512ba`).

## Related

[SETTLEMENT.md](SETTLEMENT.md), [SUPPORTED_ROUTES.md](SUPPORTED_ROUTES.md), [LIMITATIONS.md](LIMITATIONS.md).
