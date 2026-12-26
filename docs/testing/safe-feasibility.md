# Safe as beneficiary on Sepolia (F8)

Public testnet; unaudited; test assets only. Checked 26 December 2026.

**Verdict: cut. Tallyrail does not support a Safe beneficiary. Do not put it in the pitch.**

## Blocker

A Safe has no private key, and Tallyrail accepts only a personal-key signature.

- Linking a Sepolia account uses SIWE (`crates/api/src/treasury.rs:2845`, `:2886`).
- The check requires a 65-byte signature and recovers the address with secp256k1
  (`crates/api/src/identity_r3.rs:532`, `:547`). There is no EIP-1271 contract-wallet check.
- Only the linked beneficiary may retry or reclaim in the app (`may_act_for`,
  `crates/api/src/intents.rs:2497`). Nobody can link a Safe, so the app answers
  `NOT_CLAIM_BENEFICIARY` (`:2536`) and refuses to prepare the action (`:2648`, `:2837`).

Adding a second proof type is new authorization code. It was not added, and the beneficiary check
was not relaxed. No Transaction Builder export was built, because Tallyrail could not authorize or
present the Safe it was for.

## Something to know today

A quote accepts any non-zero Sepolia address as beneficiary (`crates/api/src/intents.rs:305`). If a
policy allows a Safe or other contract address, it can be funded, but the app offers no action for
the claim. The funds are not stuck if the contract can call the vault: `execute` and `reclaim`
require only `msg.sender == beneficiary` (`contracts/external/settlement/OrbitraVault.sol:276`, `:331`).
A contract that cannot make that call would strand the claim.

Now refused: for live CCTP reference deposits the API rejects a contract beneficiary (422
`UNSUPPORTED_ROUTE`; 503 if the code read fails). Since `7f512ba` it also requires the beneficiary to be a
SIWE-linked wallet of the organization, so a Safe cannot be quoted. Both are API rules, not contract rules.

## Contract-level result

`tests/e02/E02-SAFE.t.sol` uses the real Safe 1.4.1 factory and singleton on a Sepolia fork, with a
local vault, mock USDC and a mock CCTP transmitter. Nothing was broadcast. It shows:

| Attempt | Result |
|---|---|
| One owner calls `reclaim` directly | refused, vault error 1 |
| `execTransaction` with one of three signatures | refused, `GS020` |
| Two of three signatures, after the 24 h delay | Safe receives the exact net once |
| Second reclaim with two signatures | refused, `GS013`; balance unchanged |

```bash
ORBITRA_SEPOLIA_FORK_RPC=<Sepolia RPC URL> forge test --match-contract SafeReclaimForkTest
```

Without that variable the test is skipped, so the normal `forge test` run stays offline.

Not shown: a Circle message minting into a Safe-bound claim, any live Sepolia transaction, or the
Safe web app.
