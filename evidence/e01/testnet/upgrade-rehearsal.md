# Policy upgrade and rollback rehearsal, 2026-12-23

Stellar testnet, separate new test instance `CCZXLFVRJXDGY6SBTXDRHXFERRUMMUANKALMTEKDT7LVRQNWO7QR6HGR`. Script: `scripts/testnet/stellar-verify.sh` at a097166. Raw output: `upgrade-rehearsal.log`.

- V1 WASM SHA-256 `4c321196433fe3b44d36094751b373800c64ba836ebaddde777c13df8c185985` (same as the earlier deployment record).
- V2 WASM SHA-256 `01193644b85cfb848f806fb222d4d60fc44149bfb09a91203b1edfa72f15ad98`. Built from the branch source plus the patch below, never committed to contract source. It adds one view and no storage change.

| Step | Code fetched from chain | Transaction |
|---|---|---|
| deploy | V1 | f5dfe6239f20ec0900566e9b93d8ba2d380648cab1ed13725d088ea5ef99b384 |
| pin_wasm | V1 | e685d7b728590c31865bd28f28baebe0caeafd27df307b2642ab8c852b2dc1ac |
| upgrade | V2 | 8da6779793b87f05f980e59a01896646f57d320a67dce9f9611a2f4482433a43 |
| rollback | V1 | 6e570dd4f8a0ffc85b79b0aeae8ed2b68bd06cc2c935c51ac602305f4b63cad6 |

`state_commitment`, `admins_version`, `rails` and `route_pause_mask` were identical before the upgrade, after it and after the rollback.

Limits: single 1-of-1 admin (direct `upgrade`, not the quorum `upgrade_bound` path). No activated policy, open holds, balances or claims on the instance, so their survival is not shown. `rehearsal_build` was not invoked on chain. TTL not compared. No gate changes state.

## V2 patch

```diff
diff --git a/contracts/stellar/treasury-policy/src/lib.rs b/contracts/stellar/treasury-policy/src/lib.rs
index d7bb539..20d990e 100644
--- a/contracts/stellar/treasury-policy/src/lib.rs
+++ b/contracts/stellar/treasury-policy/src/lib.rs
@@ -351,6 +351,10 @@ impl TreasuryPolicy {
         exec_budget(&backend, asset, day)
     }
 
+    pub fn rehearsal_build(_env: Env) -> u32 {
+        2
+    }
+
     pub fn active_wasm(env: Env) -> Option<BytesN<32>> {
         storage::get_active_wasm(&env)
     }
```
