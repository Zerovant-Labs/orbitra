# User Guide

How a treasury team uses Orbitra on testnet today. For field-level policy semantics see [TREASURY_POLICIES](TREASURY_POLICIES.md); for recovery see [RECOVERY](RECOVERY.md).

## Where each operation is available

There is no Orbitra CLI in this repository. "Contract" means calling Soroban or Sepolia contracts directly with the `stellar` CLI or Foundry (`cast`/`forge`), as the scripts in `scripts/testnet/` do.

| Operation | Web app | REST API | SDK | Contract |
| :--- | :--- | :--- | :--- | :--- |
| Sign in, view identity | Yes | `auth/challenge`, `auth/verify`, `me` | Yes | n/a |
| Create treasury, link/unlink accounts | Yes | `treasuries`, `accounts` | Yes | n/a |
| View balances | Yes | `balances` | Yes | n/a |
| Create policy draft | Yes (`/app/policies/new`) | `policies` (POST) | Yes | n/a |
| Simulate policy against an intent | Yes | `policies/{id}/simulate` | Yes | n/a |
| Activate / revoke policy | Request flow | `activate`, `revoke` | Yes | `activate`, `revoke` |
| Pause / resume | Yes | `pause`, `resume` | Yes | `set_pause` |
| Create / revoke agent grant | Yes (`/app/agents`) | `delegations` | Yes | `delegate`, `remove` |
| Agent proposal | Yes | `agent-proposals` | Yes | n/a |
| Quote, create, evaluate intent | Yes | `quotes`, `intents`, `evaluate` | Yes | n/a |
| Approve exact intent | Yes (`/app/approvals`) | `intents/{id}/approvals` | Yes | `approve` |
| Prepare / submit / cancel | Yes | `prepare`, `submit`, `cancel` | Yes | `reserve`, `dispatch`, `void`, `expire` |
| Timeline, receipt | Yes | `timeline`, `receipt` | Yes | `outcome` (view) |
| Recovery: retry, reclaim | Yes (`/app/recovery`) | `retry`, `reclaim`, `recovery` | Yes | `OrbitraVault.execute`, `reclaim` |
| Ledger, audit, reports | Yes | `ledger`, `audit-events`, `reports` | Yes | n/a |
| Webhooks | n/a | `webhooks` | Yes | n/a |
| Inbound CCTP funding | Assisted (EOA confirmation) | route `cctp-sepolia-stellar-usdc-v1` | Yes | Sepolia burn then Stellar mint (script-driven in L02) |

Canonical operation list: [spec/openapi.yaml](../spec/openapi.yaml).

## Typical workflow

1. Sign in at the web app (`/app`). Login uses Stellar SEP-10 accounts; linked Sepolia EOAs sign destination actions separately.
2. Create or select a treasury (`/app/treasuries`, `/app/onboarding`) and link accounts (`/app/accounts`).
3. Create a policy (`/app/policies/new`): asset, routes, beneficiary, action, caps, fee ceilings, minimum, threshold, approvers, start and end (UTC). Simulate, then activate. Activation is a contract call by an admin; the policy is not active until the chain confirms.
4. Optionally grant an agent (`/app/agents`).
5. Create a transfer (`/app/transfers/new`): pick route, amount, quote, review policy evaluation.
6. Approvers approve the exact digest (`/app/approvals`). The proposer cannot approve its own intent.
7. An operator reserves and dispatches. Signing and submission are not settlement; wait for the timeline.
8. Track at `/app/transfers/[intentId]`. Final states: `COMPLETED`, `RECLAIMED`, `DENIED`, `CANCELLED`, `EXPIRED`, `FAILED_SOURCE`, `RECONCILIATION_REQUIRED`.
9. If the status is `RECOVERABLE`, the named beneficiary retries or reclaims at `/app/recovery`.
10. Review `/app/ledger` and `/app/audit`.

## Notes and boundaries

- Amounts are atomic integers. Stellar USDC has 7 decimals; Sepolia USDC has 6. Outbound CCTP and OFT amounts must be multiples of 10 atomic units (dust is rejected).
- Policy pause blocks new approvals, reservations and dispatch; it does not stop destination recovery.
- Organization registration, single-use invitations, and top-left `/app` wallet selection (`Varial`, `xBull`, `Hana`, `Albedo`, `LOBSTR`, lazy-loaded Stellar WalletConnect QR + desktop EIP-6963) are live in `main`; full browser-wallet proof matrix `L-R3-01..L-R3-13` remains `PENDING` (partial `L-R3-01`, `L-R3-02`, `L-R3-08` recorded).
- Live proofs were produced by operator harness scripts and testnet identities (see [DEMO](DEMO.md) and [TESTING](TESTING.md)); the guide above describes the app surface, not a claim that every live proof was clicked through the UI.
