# Agent Delegation

Tallyrail agents **propose**; humans **authorize**. There is no autonomous spending anywhere in the current release. An agent grant lets a named Stellar address appear as the proposer of intents within bounds, and every such intent still needs the policy's threshold of distinct admin approvals over its exact digest before an operator can reserve and dispatch it.

Sources: `contracts/stellar/treasury-policy/src/{lib,dispatch,storage}.rs` (grants), `crates/agent/src/lib.rs` and `grants.rs` (planner), `spec/openapi.yaml` (`/agent-proposals`, `/delegations`).

## Grant

A `Grant` is stored on-chain in `TreasuryPolicy`:

| Field | Type | Meaning |
| :--- | :--- | :--- |
| `id` | 32 bytes, non-zero | Unique grant id; reusing one fails with `Replay` |
| `agent` | Stellar address | The proposer. Must not be an admin, operator or the contract itself (`Auth`) |
| `route` | `u32` | One outbound route: `1` CCTP, `3` OFT or `4` ITS. Inbound (`2`) is rejected (`Route`) |
| `asset` | bytes | One source asset; must equal the intent's `source_asset` |
| `cap` | atomic units, `> 0` | **Per-proposal gross cap.** An intent's `gross` must be `<= cap` (`Budget`) |
| `until` | UTC unix seconds | Expiry; must be in the future when delegated, and the intent `deadline` may not exceed it (`Expired`) |

Important boundaries:

- `cap` limits each proposed intent. It is **not** a daily limit and not a running total. Daily and lifetime limits come only from the policy (`daily`, `exposure`).
- A grant covers one route and one asset. Several routes need several grants.
- A grant does not bypass the policy: beneficiary, action, fee, minimum, window and budget rules all still apply.

## Grant lifecycle

| Action | Contract | API | SDK | Frontend |
| :--- | :--- | :--- | :--- | :--- |
| Create | `delegate(admin, grant)` (admin auth, not paused) | `POST /api/v1/treasuries/{id}/delegations` | `delegate` | `/app/agents` |
| List | n/a | `GET .../delegations` | `delegations` | `/app/agents` |
| Revoke | `remove(admin, grant_id)` | `POST .../delegations/{delegationId}/revoke` | `revokeDelegation` | `/app/agents` |

Revocation marks the grant `revoked`. A revoked or expired grant makes later `approve` and `reserve` calls fail (`Approval` or `Expired`). An intent already dispatched is not recalled. No Tallyrail CLI exists; direct invocation uses the `stellar` CLI.

## What the agent does

The planner (`orbitra-agent`, `Planner::propose`) is deterministic. Given a snapshot (policy, grant, balances, route capability, fresh quote) it computes:

```
covered_dest = observed_destination_balance + matched_inbound_committed
deficit_dest = max(0, target - covered_dest)
deficit_source = deficit_dest * scale          (7-decimal source, 6-decimal destination: scale = 10)
bound = min(source_available, grant.cap, policy.per_intent,
            policy.daily - (used_today + held),
            policy.exposure - (lifetime_dispatched + held))
gross = min(deficit_source, bound rounded down to a multiple of scale)
```

It fails closed (no proposal) when:

- the target is already met ("no action needed"),
- the quote has expired or either finalized balance observation is stale or older than 60 seconds,
- the grant is revoked, expired, or for a different route or asset,
- gross would be dust, zero, or not equal to the quoted gross,
- policy limits leave no representable capacity.

Every proposal sets `requires_human_approval = true`. The planner has no signing key and cannot submit transactions. It is also deduplicated by a snapshot hash and lease, so the same observation does not create duplicate proposals. Any optional model output is untrusted and never reaches signing.

The planner runs as a library invoked through the API (`POST /api/v1/treasuries/{treasuryId}/agent-proposals`, SDK `propose`; list with `proposals`). This release has no scheduler that dispatches on its own; see [LIMITATIONS](LIMITATIONS.md).

## From proposal to money movement

1. **Proposal.** The agent (or an operator on its behalf) submits a proposal; the API stores an `AgentProposal` with exact quote, fee currency and `requiresHumanApproval`.
2. **Intent.** A human converts it to an intent bound to a `BoundIntent`: epoch, treasury, network hash, policy version and hash, proposer, grant id, route, chain id, assets, gross, beneficiary, action, handler, minimum, fee cap, native cap, quote hash, nonce and deadline.
3. **Exact-intent approval.** Distinct admin approvers sign `approve` over the digest of that `BoundIntent` (domain `ORBITRA/INTENT/1`). The approving admin may not be the proposer, and `until` must equal the intent deadline. Changing any field changes the digest and invalidates the approval.
4. **Reserve and dispatch.** A human-controlled operator account reserves and dispatches. The contract re-checks the grant (agent equals proposer, route, asset, expiry, `gross <= cap`) and policy limits at each step. `reserve` also needs the proposer's authorization. A proposer that is not an operator signs it first with `POST /api/v1/intents/{intentId}/proposer-authorization` (web: *Sign as proposer*; Rust SDK: `authorize_reserve`; TypeScript SDK: `reserveSigningHash` and `proposerAuthorization`). The key never leaves the signer. Both SDKs refuse to sign unless the intent argument hashes to the digest you pass. The authorization covers only `reserve` with these exact arguments, on testnet, for at most one hour.
5. **Settlement and reconciliation.** Follow [SETTLEMENT](SETTLEMENT.md) and [RECOVERY](RECOVERY.md).

## What an agent cannot do

- Approve or reserve its own proposal (it is neither admin nor operator).
- Hold or use an unrestricted signing key; Tallyrail stores no seed phrases or private keys for agents.
- Spend without the policy's threshold of admin approvals.
- Exceed `cap`, the policy's per-intent, daily or exposure limits, or use a route, asset, beneficiary or action outside the policy.
- Act on inbound funding, which is not policy-controlled.
- Raise its own limits or extend its own grant.

## Related

- [Treasury policies](TREASURY_POLICIES.md)
- Concept page: [concepts/agents-and-authorization.md](concepts/agents-and-authorization.md)
