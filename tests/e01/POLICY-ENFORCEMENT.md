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
