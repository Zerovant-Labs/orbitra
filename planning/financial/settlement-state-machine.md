# Evidence-driven lifecycle
Normative rows in `transitions.yaml` use NONE for absent state. Each row requires the listed prior, evidence, actor and network/tenant match. Store subject, machine, old and new state, actor, observedAt, effectiveAt, evidenceId, revision, attempt and digest. Enforce one compare-and-swap per revision. Replay returns prior result. Conflicts enter reconciliation. Hold out-of-order facts in inbox until causal predecessors exist. Emit effects only once per posting key even where multiple machines describe the same movement.

Policy subjects are versions. For intents, apply coupled transitions in the same transaction. Source FINALIZED also dispatches proposal, consumes HELD and starts PENDING. Destination success may advance delivery and receipt together. Reference success consumes the claim. Reclaim abandons the action. No off-chain update can move contract balances. The assisted funding route skips reservation and action. Transfer-only completion needs final matching receipt and reconciled credit. Failed wallet signing leaves PREPARED until void or expiry. A wallet rejection before broadcast lease may discard the unsigned preparation. No lease timeout proves failure.

Public projection takes the first applicable status below. Disputed, receipt missing after contradictory evidence, impossible sequence or finality conflict always forces RECONCILIATION_REQUIRED. Append incident and suppress spends on affected account until reviewed.
1. RECLAIMED or COMPLETED with final proof. Never infer from a submitted transaction.
2. RETRY_PENDING, RECOVERABLE, ACTION_FAILED, ACTION_PENDING, RECEIVED, DELIVERED, DELAYED or PENDING in that order.
3. FAILED_SOURCE or FINALIZED, then SUBMITTED or SUBMISSION_UNKNOWN. Unknown takes precedence over wall-clock expiry.
4. CANCELLED, EXPIRED, DENIED, PREPARED, RESERVED (HELD), AUTHORIZED, AWAITING_APPROVAL, DRAFT.

A retry transaction that reverts before emitting an action result leaves the underlying claim unchanged. Close the attempt from its final receipt, clear the pending overlay and expose the prior chain status. A finalized rejection consumes that attempt number. Keep observing delayed transfers indefinitely. For an unfinalized EVM reorg discard provisional projections and rewind. A finalized conflict on either network is an incident. A Stellar testnet reset creates a new environment epoch and never an automatic replay.

| Rule | Machine | From | To | Authority and condition | Effect | Display |
|---|---|---|---|---|---|---|
| TR-001 | policy | NONE | DRAFT | ADMIN · valid unsaved version hash | none | Policy drafted |
| TR-002 | policy | DRAFT | ACTIVE | ADMIN · final activate event and next version | supersede old atomically | Policy active |
| TR-003 | policy | ACTIVE | PAUSED | ADMIN · pause event | treasury-wide pause blocks approvals, holds, dispatch; version unchanged | New transfers paused |
| TR-004 | policy | PAUSED | ACTIVE | ADMIN · resume event within window | treasury-wide unpause; dispatch revalidates | Policy resumed |
| TR-005 | policy | ACTIVE, PAUSED | REVOKED | ADMIN · revoke or supersede event | flag only: approvals unusable; holds stay counted until void or expiry | Policy revoked |
| TR-006 | policy | ACTIVE, PAUSED | EXPIRED | CLOCK · final ledger at end | no new spends | Policy expired |
| TR-007 | proposal | NONE | DRAFT | MEMBER · quote and unique canonical digest | none | Draft saved |
| TR-008 | proposal | DRAFT | DENIED | ENGINE · failed predicate and input snapshot | none | Policy denied |
| TR-009 | proposal | DRAFT | AWAITING_APPROVAL | ENGINE · all predicates pass | none | Approval required |
| TR-010 | proposal | AWAITING_APPROVAL | AUTHORIZED | ADMIN · final approval threshold or assisted owner confirmation | none | Approved |
| TR-011 | proposal | DRAFT, AWAITING_APPROVAL, AUTHORIZED | CANCELLED | HUMAN · no dispatch and no outstanding executable authorization or final invalidation | release only if safe | Cancelled before dispatch |
| TR-012 | proposal | DRAFT, AWAITING_APPROVAL, AUTHORIZED | EXPIRED | CLOCK · final deadline and absence of dispatch proved | release only if safe | Expired before dispatch |
| TR-013 | proposal | AUTHORIZED | DISPATCHED | CHAIN · canonical burn or debit | consume once | Sent from source |
| TR-014 | reservation | NONE | HELD | CONTRACT · successful reserve for approved digest | hold gross | Budget reserved |
| TR-015 | reservation | HELD | USED | CONTRACT · dispatch in same invocation as debit | held to daily spent | Budget used |
| TR-016 | reservation | HELD | RELEASED | CONTRACT · cancel or expiry with unused nonce | release gross | Reservation released |
| TR-017 | source | NONE | PREPARED | OPERATOR · fresh simulation and exclusive nonce | retain | Ready to sign |
| TR-018 | source | PREPARED | SUBMISSION_UNKNOWN | OPERATOR · signed broadcast lease created before wallet send | retain | Check submission before retrying |
| TR-019 | source | SUBMISSION_UNKNOWN | SUBMITTED | INDEXER · matching tx hash observed | retain | Submitted |
| TR-020 | source | SUBMITTED, SUBMISSION_UNKNOWN | FAILED_SOURCE | INDEXER · final revert or proof transaction can never execute and intent invalidated | release after final void | Source failed |
| TR-021 | source | SUBMITTED, SUBMISSION_UNKNOWN, PREPARED | FINALIZED | INDEXER · successful finalized debit and matching intent | consume | Source confirmed |
| TR-022 | delivery | NONE | PENDING | INDEXER · final source and provider key | in flight | Waiting for delivery |
| TR-023 | delivery | PENDING | DELAYED | CLOCK · 30 minutes since final source without destination proof | retain | Delivery delayed |
| TR-024 | delivery | PENDING, DELAYED | DELIVERED | INDEXER · final matching provider destination execution | await credit | Provider delivered |
| TR-025 | receipt | NONE | RECEIVED | INDEXER · delivered and exact token delta with matching message | credit actual | Funds received |
| TR-026 | receipt | NONE, RECEIVED | DISPUTED | INDEXER · mismatch or evidence conflict | freeze affected projection | Reconciliation required |
| TR-027 | receipt | DISPUTED | RECEIVED | REVIEW · fresh finalized proof and signed adjustment | correct by difference | Receipt reconciled |
| TR-028 | action | NONE | ACTION_PENDING | INDEXER · funded claim and reconciled receipt | segregate net | Deposit pending |
| TR-029 | action | ACTION_PENDING, RETRY_PENDING | ACTION_FAILED | BENEFICIARY · final caught reference rejection event with funds retained | retain claim | Deposit failed |
| TR-030 | action | ACTION_FAILED | RETRY_PENDING | BENEFICIARY · approved next attempt with open claim | retain claim | Retry requested |
| TR-031 | action | ACTION_PENDING, RETRY_PENDING | COMPLETED | BENEFICIARY · final deposit event and exact credit | consume claim | Deposit confirmed |
| TR-032 | action | ACTION_PENDING, ACTION_FAILED, RETRY_PENDING | ABANDONED | BENEFICIARY · final reclaim event | consume claim | Deposit closed |
| TR-033 | recovery | NONE | FUNDED | VAULT · accepted attestation and mint delta | lock actual | Funds in vault |
| TR-034 | recovery | FUNDED | RECOVERABLE | VAULT · caught failure or 24 hours since funding without completion | retain | Retry or reclaim |
| TR-035 | recovery | RECOVERABLE | RECLAIMED | BENEFICIARY · final exact beneficiary payout | debit claim | Reclaimed on destination |
| TR-036 | recovery | FUNDED, RECOVERABLE | SPENT | VAULT · final reference credit | debit claim | Claim applied |

## Off-chain status consistency
TERMINAL applies within a machine. A receipt under successful review may transition to disputed on later contradictory evidence. A previously completed outcome remains immutable history while the overlay requires reconciliation. A revoked policy leaves existing in-flight claims under their recorded beneficiary. The recovery claim's 24-hour condition begins at the destination block timestamp. Retry eligibility after a failure and reclaim eligibility after timeout are independent from original quote expiry. An expired or cancelled preparation cannot generate a new source dispatch on an old approval.

For quote-only failures return a Decision with failed predicates. A pre-dispatch transaction void by admin has to be independently observed before releasing HELD. Denied proposals never instantiate a hold. An observed failed source transaction alone does not prove the digest cannot be reused by another signer. Invalidate any existing authorization first. A voided funding acknowledgment can never invalidate the independent EVM signature. Track any later external credit as a separate observation.
