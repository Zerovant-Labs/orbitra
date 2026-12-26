# Glossary

Terms as used in the Tallyrail docs and `spec/`. Canonical definitions live in [spec/domain-types.yaml](../spec/domain-types.yaml) and the contract sources.

**Approval.** An admin's on-chain signature over one intent digest, valid until the intent deadline. The proposer cannot approve its own intent. See [Treasury policies](TREASURY_POLICIES.md).

**Approver.** An admin address listed in a policy's `approvers`. A policy needs `threshold` distinct approvals.

**Atomic units.** Smallest indivisible amount of an asset, serialized as an exact integer string. Stellar USDC has 7 decimals; Sepolia USDC, `ORBLZ` (shared) and `ORBAX` use 6. See [Money, fees and finality](concepts/money-fees-and-finality.md).

**Attempt.** The sequence number passed to `OrbitraVault.execute(digest, attempt)`. It must equal the last attempt plus one. See [Recovery](RECOVERY.md).

**Beneficiary.** The 20-byte Sepolia address that receives funds and is the only caller allowed to `execute`, retry or `reclaim` a vault claim.

**Bridge delivery vs settlement.** Delivery means the provider moved funds. Settlement means the intended destination action also completed. See [Settlement](SETTLEMENT.md).

**CCTP domain.** Circle's chain identifier: Stellar is `27`, Ethereum Sepolia is `0`. Not an EVM chain ID.

**Claim.** The segregated record in `OrbitraVault` created when CCTP funds arrive, keyed by intent digest. States include funded, recoverable, spent and reclaimed.

**Daily cap.** Policy limit on `used + held` for the policy asset per UTC day.

**Deadline.** Timestamp after which an intent can no longer be approved, reserved or dispatched. Must not exceed the policy end or the next UTC midnight.

**Delegation / Grant.** On-chain authority for one agent address, bound to one route, one asset, a per-proposal amount cap and an expiry. A grant cap is not a daily limit. See [Agent delegation](AGENT_DELEGATION.md).

**Digest.** Hash of a bound intent under the domain `ORBITRA/INTENT/1`. Approvals, holds and claims are keyed by it.

**EID.** LayerZero endpoint ID: Stellar testnet `40600`, Ethereum Sepolia `40161`.

**Exposure (ceiling).** Cumulative lifetime amount dispatched for the policy asset. It is not released when transfers complete.

**Fee cap.** Absolute maximum provider fee in source-asset atomic units. Not a percentage.

**Funding approval.** Single-use admin approval of an inbound funding digest via `approve_funding`. Inbound CCTP is not otherwise policy-controlled.

**Hold / Reservation.** Budget reserved by `reserve` for an approved intent. It becomes dispatched on `dispatch`, or is released by `void` or `expire`.

**Hook (ORB1).** The 92-byte payload carried with an outbound CCTP message: magic `ORB1`, digest, beneficiary, reference deposit and minimum.

**Intent.** A bounded request to move a specific amount over a specific route to a specific beneficiary with a specific action, bound to a policy version, fee ceilings, nonce and deadline.

**Native cap.** Policy ceiling on the native-token (XLM, stroops) amount an intent may authorize.

**Nonce.** Unique value in an intent that prevents replay. Also the CCTP message nonce tracked by `usedNonce`.

**Operator.** Contract role that reserves and dispatches approved intents. Cannot approve.

**Policy version.** Immutable rule set activated as `current + 1`. Activating supersedes the previous version.

**Proposal.** An explainable, bounded suggestion produced by the agent planner. It requires human approval and cannot dispatch.

**Reclaim.** Beneficiary-only, single-use return of the exact funded claim amount on Sepolia. It is not a reversal of the bridge transfer.

**Recoverable.** Claim state in which retry or reclaim is available. See [Recovery](RECOVERY.md).

**Reconciliation.** Comparison of observed on-chain amounts, fees and ledger entries. Missing evidence is unknown, never success.

**Route.** One directed provider path for one asset, for example `cctp-stellar-sepolia-usdc-v1`. See [Supported routes](SUPPORTED_ROUTES.md).

**SAC.** Stellar Asset Contract, the Soroban wrapper for a classic Stellar asset (used for `ORBLZ`).

**SEP-10.** Stellar web authentication standard used for the app session login.

**Status.** Public derived state of an intent, for example `RECEIVED`, `RECOVERABLE`, `COMPLETED`, `RECLAIMED`. Full list in [Settlement](SETTLEMENT.md).

**Transfer vs transfer-and-action.** `TRANSFER` only moves tokens. `TRANSFER_AND_ACTION` also runs a destination action (`REFERENCE_DEPOSIT`).
