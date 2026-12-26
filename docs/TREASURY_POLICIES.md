# Treasury Policies

A treasury policy is the on-chain rulebook that decides whether an outbound settlement may be approved, reserved and dispatched. It lives in the Soroban `TreasuryPolicy` contract (`contracts/stellar/treasury-policy/`). The API and database mirror it for display and workflow, but they never authorize token movement.

Canonical sources: `contracts/stellar/treasury-policy/src/{lib,dispatch,storage}.rs` (enforcement), `spec/openapi.yaml` (HTTP), `spec/domain-types.yaml` (wire types).

## What a policy governs

- One policy version governs exactly **one source asset**. An intent whose `source_asset` differs from `Rules.asset` is rejected with `Route`.
- It governs **outbound** routes only (Stellar to Sepolia): CCTP (`1`), LayerZero OFT (`3`), Axelar ITS (`4`). Route `2` (inbound CCTP) is never policy-controlled; any intent with route `2` is rejected. Inbound funding uses single-use `approve_funding` admin approvals instead (see [Inbound funding](#inbound-funding-is-not-policy-controlled)).
- Amounts are integers in the asset's smallest unit (Stellar USDC = 7 decimals, so `10000000` = 1 USDC). Public APIs serialize them as decimal strings.

## Roles

| Role | Set at | Can do |
| :--- | :--- | :--- |
| Admin (up to 8) | contract constructor | activate/revoke policies, pause, delegate/remove grants, approve intents, void, upgrade WASM |
| Operator (up to 8) | contract constructor | `reserve` and `dispatch` approved intents |
| Agent | `delegate` grant | propose intents within a grant; can never be an admin, operator or the contract itself |
| Rail contracts | `set_rails` | called by `dispatch` only |

Admins, operators and rails must be disjoint sets.

## Policy fields (`Rules`)

| Field | Type / unit | Meaning | Validation at `activate` |
| :--- | :--- | :--- | :--- |
| `start` | UTC unix seconds | Policy usable from this time (inclusive) | `start < end` |
| `end` | UTC unix seconds | Policy unusable from this time (exclusive); intent deadlines may not exceed it | `start < end` |
| `asset` | bytes (canonical Stellar asset id) | The single source asset governed | non-empty, at most 150 bytes |
| `routes` | list of `u32` | Allowed outbound routes: `1` CCTP, `3` OFT, `4` ITS | 1-8 entries, strictly ascending, each in `1..=4` |
| `beneficiaries` | list of bytes | Allowed destination recipients (20-byte Sepolia addresses for outbound) | 1-8 entries, strictly ascending, non-empty, at most 64 bytes, not the zero address |
| `actions` | list of `u32` | Allowed destination actions: `0` TRANSFER, `1` REFERENCE_DEPOSIT | 1-8 entries, strictly ascending, each `0` or `1` |
| `per_intent` | source-asset atomic | Maximum `gross` of a single intent | `> 0` |
| `daily` | source-asset atomic | Maximum spend per UTC day (used + held) | `per_intent <= daily` |
| `exposure` | source-asset atomic | Cumulative lifetime ceiling on dispatched + held amount | `daily <= exposure` |
| `fee_cap` | source-asset atomic, absolute | Maximum provider fee an intent may authorize | `>= 0` |
| `native_cap` | XLM stroops, absolute | Maximum native-token (XLM) expenditure an intent may authorize | `>= 0` |
| `minimum` | atomic, destination-side units for CCTP/OFT | Floor for the net amount that must arrive | `> 0` |
| `threshold` | count | Number of distinct admin approvals required per intent | `1 <= threshold <= len(approvers)` |
| `approvers` | list of Stellar addresses | Admins eligible to approve | 1-8 entries, strictly ascending by StrKey, every entry must be a current admin |

Semantics that are easy to get wrong:

- **`exposure` is cumulative.** It counts everything ever dispatched (`lifetime`) plus currently held reservations. Dispatched amount is never released back, even when the transfer completes or is later reclaimed on the destination. `void` and `expire` release only *held* (not yet dispatched) amounts. Raising capacity requires activating a new policy version with a higher `exposure`. The lifetime counter is kept per asset, not per version.
- **`fee_cap` is an absolute amount**, in source-asset atomic units, not a percentage. An intent's `fee_cap` must be `<= Rules.fee_cap` and strictly less than its `gross`.
- **`native_cap` is a ceiling on the intent's declared native-token spend**, not a daily limit.
- **`daily` resets at 00:00 UTC.** Each day's used amount is tracked separately; held amounts count against the day they are reserved and dispatched.
- **`minimum`** applies to the net amount after fees. For CCTP and OFT, net is computed on the 6-decimal destination side: `net = gross/10 - fee_cap/10`.
- **Dust is rejected.** For CCTP and OFT, `gross` and `fee_cap` must be multiples of `10` (7 to 6 decimals). OFT additionally requires the shared-decimals amount to fit in `u64`.
- **Handler rule.** CCTP + `REFERENCE_DEPOSIT` requires a non-zero destination `handler`; OFT/ITS + `TRANSFER` requires a zero handler. Other route/action pairs are rejected with `Route`.

## Example configuration

A small operations treasury, USDC (7 decimals), three admins, 2-of-3 approvals:

| Field | Value | Human meaning |
| :--- | :--- | :--- |
| `start` / `end` | `2026-12-01T00:00Z` / `2027-03-01T00:00Z` | usable for three months |
| `asset` | Stellar testnet USDC | only USDC |
| `routes` | `[1]` | CCTP outbound only |
| `beneficiaries` | `[0x2A49...]` (one Sepolia address) | one approved recipient |
| `actions` | `[0, 1]` | plain transfer or reference deposit |
| `per_intent` | `30000000` | 3 USDC |
| `daily` | `40000000` | 4 USDC |
| `exposure` | `60000000` | 6 USDC lifetime |
| `fee_cap` | `100000` | 0.01 USDC |
| `native_cap` | `50000000` | 5 XLM |
| `minimum` | `100000` | 0.1 USDC arrives (destination units) |
| `threshold` | `2` | two approvals |
| `approvers` | admins A, B, C (sorted) | any two |

### Walk-through

A proposer (operator) creates an intent: route `1`, `REFERENCE_DEPOSIT`, `gross = 20000000` (2 USDC), `fee_cap = 100000`, `minimum = 100000`, deadline today 18:00 UTC.

1. **Approve.** Admin A calls `approve(intent, until = deadline)`. Checks: A is an admin and an approver, A is not the proposer, policy version equals current and not revoked, `policy_hash` matches, route/beneficiary/action/amount/fee rules pass, `until == deadline`, now is inside `[start, end)`. Admin B does the same. Each approval is recorded per `(digest, admin)`. The contract does not check `per_intent`, `daily` or `exposure` here; the API refuses to prepare an approval over any of them, or under a policy that is no longer active.
2. **Reserve.** An operator calls `reserve(intent)`. Checks repeat, plus: deadline `<=` next UTC midnight, at least `threshold` approvals from non-proposer approvers whose `until == deadline`, `gross <= per_intent`, `used_today + held + gross <= daily`, `lifetime + held + gross <= exposure`. On success the intent is `HELD` and the nonce is consumed.
3. **Dispatch.** An operator calls `dispatch(intent)`. The stored hold must equal the intent exactly; checks repeat; the matching rail contract is invoked. On a rail failure the counters roll back and the intent stays `HELD`. On success `held` decreases and `used_today` and `lifetime` increase by `gross`.
4. **Second intent the same day** of `20000000`: `used (2) + held (0) + gross (2) = 4 <= daily (4)` passes. A third of `10000000` would make `used + gross = 5 > 4` and fails `Budget`. After 00:00 UTC the daily counter restarts, but `lifetime` stays at 4 of 6 USDC.

## Lifecycle

| Step | Contract entrypoint | Who | Notes |
| :--- | :--- | :--- | :--- |
| Activate | `activate(admin, version, rules)` | admin | `version` must equal `current + 1`; supersedes the prior version atomically; computes policy hash with domain `ORBITRA/POLICY/1` |
| Simulate | none on-chain | API `.../policies/{policyId}/simulate` | side-effect free evaluation against a scoped intent |
| Approve | `approve(admin, intent, until)` | admin approver | cannot be the proposer; `until` must equal `intent.deadline` |
| Reserve | `reserve(operator, intent)` | operator | holds budget; one nonce per intent |
| Dispatch | `dispatch(operator, intent)` | operator | calls the rail; moves held to used/lifetime |
| Void | `void(admin, digest)` | admin | releases a held amount, or voids an approved-but-unreserved digest |
| Expire | `expire(digest)` | anyone | releases a held amount once `now > deadline` |
| Revoke | `revoke(admin, version)` | admin | revoked version fails `approve`/`reserve`/`dispatch` with `Version`; amounts already dispatched are unaffected |
| Pause | `set_pause(admin, true)` | admin | blocks `delegate`, `approve`, `approve_funding`, `reserve`, `dispatch`; `void` and `expire` still work; destination-side recovery is unaffected |
| Resume | `set_pause(admin, false)` | admin | |
| Inspect | `policy`, `outcome`, `budget` | anyone | `budget(asset, day)` returns `(used, held, lifetime)` |

Policy versions are immutable once activated. Changing any field means activating a new version. The off-chain policy state machine (`DRAFT`, `ACTIVE`, `PAUSED`, `REVOKED`, `EXPIRED`) is in `spec/transitions.yaml`.

Approvals bind to the exact intent digest (`ORBITRA/INTENT/1`), so altering route, beneficiary, action, amount, fees, nonce or deadline after approval produces a different digest and the approval no longer applies.

## Inbound funding is not policy-controlled

Sepolia to Stellar CCTP funding (`cctp-sepolia-stellar-usdc-v1`) does not pass through `reserve` or `dispatch` and does not consume `per_intent`, `daily` or `exposure`. An admin may record a single-use `approve_funding(admin, digest, until)`; each digest can be funded once.

## Error codes (`ContractError`)

| Code | Name | Typical cause |
| :--- | :--- | :--- |
| 1 | `Auth` | caller is not an admin/operator/approver, or proposer self-approval |
| 2 | `Version` | wrong or revoked policy version, bad `activate` version number |
| 3 | `Paused` | treasury paused |
| 4 | `Expired` | outside `[start, end)`, deadline passed, or deadline beyond next UTC midnight |
| 5 | `Route` | route, asset or action not allowed or mismatched |
| 6 | `Amount` | dust, non-positive or out-of-range amount, net below minimum |
| 7 | `Budget` | `per_intent`, `daily`, `exposure` or `minimum` violated |
| 8 | `Approval` | threshold not met, missing or revoked grant |
| 9 | `Replay` | nonce, digest or approval already used |
| 10 | `Recipient` | beneficiary or handler not allowed |
| 11 | `Fee` | fee or native cap exceeds policy, or fee `>= gross` |
| 12 | `Evidence` | policy hash or held-intent mismatch |
| 13 | `State` | invalid state transition or epoch/treasury mismatch |
| 14 | `Provider` | rail resolution or call failed |
| 15 | `Capacity` | list/storage capacity exceeded |
| 16 | `Resource` | resource budget (Soroban limits) exceeded |

## Where each operation is available

There is no Orbitra-branded CLI in this repository. "Direct contract" means invoking the Soroban contract, for example with the `stellar` CLI.

| Operation | Frontend (`/app`) | API (`/api/v1`) | SDK (`@orbitra/sdk`, `orbitra-sdk`) | Direct contract |
| :--- | :--- | :--- | :--- | :--- |
| Create policy draft | `/app/policies/new` | `POST .../policies` | `createPolicy` | n/a |
| List / inspect | `/app/policies` | `GET .../policies[/{id}]` | `policies`, `policy` | `policy`, `outcome`, `budget` |
| Simulate | policies page | `POST .../simulate` | `simulate` | n/a |
| Activate | policies page | `POST .../activate` (prepares; confirmed on-chain) | `activate` | `activate` |
| Revoke | policies page | `POST .../revoke` | `revokePolicy` | `revoke` |
| Pause / resume | settings/treasury | `POST .../pause`, `.../resume` | `pause`, `resume` | `set_pause` |
| Create intent / evaluate | `/app/transfers/new` | `POST .../intents`, `.../evaluate` | `createIntent`, `evaluate` | n/a |
| Approve | `/app/approvals` | `POST /intents/{id}/approvals` | `approve` | `approve` |
| Prepare / submit (reserve, dispatch) | transfer flow | `.../prepare`, `.../submit` | `prepare`, `submit` | `reserve`, `dispatch` |
| Cancel / void | transfer detail | `.../cancel` | `cancel` | `void`, `expire` |
| Delegate agent | `/app/agents` | `POST .../delegations` | `delegate` | `delegate`, `remove` |

API activation and approvals return prepared transactions; they take effect only when the signed transaction is confirmed on Stellar. An API or database row is never proof that a policy is active.

## Related

- [Agent delegation](AGENT_DELEGATION.md)
- [Limitations](LIMITATIONS.md)
- Concept page: [concepts/policies.md](concepts/policies.md)
