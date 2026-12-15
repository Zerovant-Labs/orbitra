# Deterministic examples
Each independent row starts with 10.0000000 Stellar test USDC and zero destination balance. Unless specified, gross = 2.0000000, fee = 0.010000 USDC, minimum = 1.990000. Illustrative gas per submitted source is 0.0010000 XLM and each successful destination transaction costs 0.0001 test ETH, paid by separate operators. These are fixtures, never fee estimates.

| Scenario | Source / hold | Destination USDC | Reconciliation |
|---|---|---|---|
| Success with gross 1.0000000 and minimum .990000 | 9 / 0 | .99 deposit | 9 + .99 + .01 = 10, two destination gas charges |
| Source revert then void | 10 / 0 | 0 | 10 principal, XLM charged once |
| Unknown | 10 observed / 2 | 0 | 8 available, no resend |
| Delayed | 8 / 0 | 0 | 2 transit until receipt, then 1.99 funded plus .01 fee |
| Lower fee | 8 / 0 | 1.995 funded | .005 actual fee, residual quote released |
| Short receipt | 8 / 0 | 1.98 disputed | .01 fee and .01 missing, freeze |
| Failed action | 8 / 0 | 1.99 claim | no deposit, two destination gas charges |
| Retry after action broadcast reverts, with gross 1.0000000 and minimum .990000 | 9 / 0 | .99 deposit | The revert preserves the funded claim and attempt number. The beneficiary prepares the same next attempt after confirming the revert. The successful call consumes the claim. Total destination gas .0003 ETH. |
| Reclaim | 8 / 0 | 1.99 beneficiary | claim zero, total destination gas .0003 ETH |
| Denied | 10 / 0 | 0 | 2 requested against 1 limit, no gas |
| Concurrent | 10 / 2 | 0 | two 2 requests against 3 daily, first holds 2, second denied |
| Dust | 10 / 0 | 0 | 2.0000001 rejected before signing |
OFT example locks 10,000,000 ORBLZ subunits, issues 1,000,000 remote units and leaves zero dust. ITS burns 1,000,000 ORBAX and mints 1,000,000 remote units. These balances never contribute to the USDC totals.

## Boundary and reset vectors
- Fee ceiling example. Source 10.0000000 USDC, gross 1.0000000, fee estimate 0.005000 and maximum 0.006000 in destination units. A signed minimum of 0.994000 is feasible. A minimum of 0.995000 requires tightening the maximum to 0.005000 before approval. With actual fee 0.005000 post 0.995000 to the claim. Source 9.0000000 plus 0.995000 and 0.005000 equals opening 10.0000000.
- Midnight. Used 2.0000000 of 3.0000000, held 1.0000000. At 00:00 UTC a closed-ledger expiry makes the old hold unusable. Release only after final proof. New day used 0, remaining daily 3.0000000, lifetime dispatched still 2.0000000. With lifetime cap 4.0000000, dispatch capacity is 2.0000000 at most.
- Wrong valuation. ORBLZ balance 100 cannot fund a 1 USDC shortfall. Eligible USDC remains zero. Deny with UNSUPPORTED_ROUTE instead of quoting a synthetic exchange.
- Competing claim. Fund one .990000 USDC slot and wait 24 hours. If reclaim wins, the beneficiary gets .990000 and a later execute fails. If deposit wins, credit .990000 and reject reclaim. If deposit fails, claim remains .990000. Both operations use the same claim slot and serialized state.
