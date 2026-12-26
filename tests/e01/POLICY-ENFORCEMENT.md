# Where each treasury rule is enforced (contract side)

Source: `contracts/stellar/treasury-policy/src`. `validate` is `storage.rs` `validate_intent_with_backend`,
`reserve` is `lib.rs` `reserve_inner`, `dispatch` is `dispatch.rs` `dispatch_inner`. All of it is Soroban code;
API or web checks in front of it are conveniences only.

| Rule | Enforced in | Error |
|---|---|---|
| Caller is a current operator | reserve, dispatch | `Auth` |
| Global, route and asset pause | approve, reserve, dispatch, delegate | `Paused` |
| Current, unrevoked policy version | reserve, dispatch | `Version` |
| Policy digest matches the active rules | reserve, dispatch | `Evidence` |
| Route, asset, action, Sepolia chain, network | validate (reserve, dispatch) | `Route` |
| Beneficiary allow list, handler shape | validate (reserve, dispatch) | `Recipient` |
| Amount above zero, no 7th-decimal dust on CCTP and OFT, net at least the intent minimum | validate (reserve, dispatch) | `Amount` |
| Fee below gross and within `fee_cap` and `native_cap` | validate (reserve, dispatch) | `Fee` |
| Intent minimum at least the policy minimum | validate (reserve, dispatch) | `Budget` |
| Policy window, deadline within window and before next UTC midnight | reserve, dispatch | `Expired` |
| Nonce and digest unused | reserve | `Replay` |
| Only an unchanged held intent is sent, once | dispatch | `State`, `Evidence` |
| Delegated grant still valid | reserve, dispatch | `Auth`, `Route`, `Expired`, `Approval` |
| Distinct listed admin approvals, proposer excluded, larger quorum on cumulative spend | reserve, dispatch | `Approval` |
| Per-payment, daily and rolling 24h caps | reserve, dispatch |
| Exposure cap over lifetime spend plus open holds | reserve | `Budget` |
| Rail configuration unchanged since approval | reserve, dispatch | `Route` |
| Loosening a policy waits 86,400 s | `queue_policy`, `activate_pending` | `State` |

Not enforced by the contract: quote freshness for v1 intents (only `quote_hash` is bound), recipients on the
destination chain beyond the listed 20-byte address, and anything that happens on Sepolia after dispatch
(`OrbitraVault` enforces that side).

## F3.1 / T04: which test proves which refusal

Run `cargo test --locked -p orbitra-treasury-policy`. "Host" means the real Soroban host with the
CCTP rail and a token contract, natively compiled, per-call mocked signatures and a stub Circle
messenger. The other tests call the contract logic over a simulated backend.

| Case | Error | Host | Also |
|---|---|---|---|
| Over the per-payment cap, fully approved | reserve `Budget`; dispatch `State` (never held) | `host_refusals_move_nothing_then_a_quorum_approved_payment_burns` | `gov_18_hard_rules_hold_with_every_exception_present` |
| Over the daily cap | `Budget` | none | `t_002_two_reservations_of_two_against_cap_three_yield_one_hold` |
| Payee outside the allow list | `Recipient` at approve, reserve, dispatch | same host test | `gov_14_unmapped_payee_blocks_approval_reserve_and_dispatch`, `gov_18_hard_rules_hold_with_every_exception_present` |
| Payee swapped after approval (both listed) | `Approval`, approval not consumed | none | `t_003_alter_chain_action_signer_or_recipient_rejects_without_consuming_approval` |
| One of two approvals | reserve `Approval`; dispatch `State` | same host test, `host_missing_or_foreign_signature_is_refused` | `e01_b2_threshold_two_and_delegated_agent_proposal` |
| Smaller payment with two approvals | accepted: exact debit, allowance 0, hook carries the digest | same host test | `host_policy_to_burn_with_monthly_limit_on_day_31` |

`approve` does not check the per-payment or daily caps: an admin can sign an intent that `reserve`
then refuses. No funds move. The API now refuses to prepare an approval over the per-payment, daily or
exposure limit, or under a policy that is no longer active (assisted funding: per-payment cap only). A
signature made outside the API is not covered, so "approved" must not read as "within limits".
None of these runs is testnet evidence.
