# User Guide

How a treasury team uses Tallyrail on testnet today. For field-level policy semantics see [TREASURY_POLICIES](TREASURY_POLICIES.md); for recovery see [RECOVERY](RECOVERY.md).

## Where each operation is available

There is no Tallyrail CLI in this repository. "Contract" means calling Soroban or Sepolia contracts directly with the `stellar` CLI or Foundry (`cast`/`forge`), as the scripts in `scripts/testnet/` do.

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
| Inbound CCTP funding | Yes (run once without a manual step, scripted wallet) | route `cctp-sepolia-stellar-usdc-v1` | Yes | Sepolia burn then Stellar mint |

Canonical operation list: [spec/openapi.yaml](../spec/openapi.yaml).

## Typical workflow

1. Sign in at the web app (`/app`). Login uses Stellar SEP-10 accounts; linked Sepolia EOAs sign destination actions separately.
2. Create or select a treasury (`/app/treasuries`, `/app/onboarding`) and link accounts (`/app/accounts`).
3. Create a policy (`/app/policies/new`): asset, routes, beneficiary, action, caps, fee ceilings, minimum, threshold, approvers, start and end (UTC). Simulate, then activate. Activation is a contract call by an admin; the policy is not active until the chain confirms.
4. Optionally grant an agent (`/app/agents`).
5. Create a transfer (`/app/transfers/new`): pick route, amount, quote, review policy evaluation. For a live reference deposit the beneficiary must be a Sepolia wallet your organization linked by signing in with it.
6. Approvers approve the exact digest (`/app/approvals`). The proposer cannot approve its own intent. The API refuses an approval over the per-payment, daily, exposure, rolling 24-hour, weekly or monthly limit, or under a policy that is no longer active. To pay over a weekly or monthly limit, have two admins record an exception for the intent before approving.
7. An operator reserves and dispatches. On the transfer page, then send the offered `Mint on Sepolia` and deposit steps, or `Mint on Stellar` for inbound funding. Signing and submission are not settlement; wait for the timeline. Sepolia finality takes about 13 to 19 minutes.
8. Track at `/app/transfers/[intentId]`. Final states: `COMPLETED`, `RECLAIMED`, `DENIED`, `CANCELLED`, `EXPIRED`, `FAILED_SOURCE`, `RECONCILIATION_REQUIRED`.
9. If the status is `RECOVERABLE`, the named beneficiary retries or reclaims at `/app/recovery`.
10. Review `/app/ledger` and `/app/audit`.

## Notes and boundaries

- Amounts are atomic integers. Stellar USDC has 7 decimals; Sepolia USDC has 6. Outbound CCTP and OFT amounts must be multiples of 10 atomic units (dust is rejected).
- Policy pause blocks new approvals, reservations and dispatch; it does not stop destination recovery.
- Organization registration, single-use invitations and the top-bar wallet setup popup are in `main`. A full browser-extension proof matrix `L-R3-01..L-R3-13` remains `PENDING`.
- The `L01`-`L08` proofs were produced by operator harness scripts (see [DEMO](DEMO.md) and [TESTING](TESTING.md)). Web app runs with a scripted wallet are in the [web verification record](testing/web-verification.md).
