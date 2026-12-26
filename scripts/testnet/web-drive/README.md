# Web drive scripts (testnet only)

Drive the running web app with real testnet signatures. A stub stands in for the browser wallet
extension and signs with a Stellar CLI identity (and, for `mint.mjs`, a `cast` keystore account).
No script holds a key. Start the stack first: [web verification](../../../docs/testing/web-verification.md#rerun).

Needs: `source .orbitra/activate.sh`, Chrome, `playwright-core` (`ORBITRA_PLAYWRIGHT_CORE`),
`stellar` CLI identities `orb-admin` and `orb-op`, `pnpm install` done.

| Script | Does |
|---|---|
| `front.mjs` | TLS front `:3443` to web `:3000` (needs `cert.pem`, `key.pem` in the current directory) |
| `flow.mjs` | Outbound transfer to `DISPATCHED`: quote, intent, approve, reserve, dispatch |
| `mint.mjs <intentId>` | Sepolia mint, then deposit, to `COMPLETED` |
| `release.mjs <intentId>...` | Cancel and release on-chain holds |
| `verify.mjs <txHash>...` | `/verify` page result per hash |
| `wallet.mjs`, `lib.mjs` | Wallet stub, sign-in, confirmation dialog |

```bash
export ORBITRA_ORG_ID=<organization id>
export ORBITRA_BENEFICIARY=<linked Sepolia wallet on the policy allowlist>
export SEPOLIA_DEPLOYER_ADDRESS=<same address; its key is in the cast keystore>
node scripts/testnet/web-drive/flow.mjs
node scripts/testnet/web-drive/mint.mjs <intentId>
```

Organization, treasury, account link, invite and policy setup are done once by hand in the web app
(`/app/onboarding`, `/app/treasuries`, `/app/accounts`, `/app/policies`).

The API refuses a reference deposit unless the beneficiary is a wallet of the organization that was
linked by signing in with it. Link the Sepolia beneficiary in `/app/accounts` before `flow.mjs`.

The scripts log API paths and failed request bodies. Do not commit their output.
