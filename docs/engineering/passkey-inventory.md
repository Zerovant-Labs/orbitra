# Passkey inventory (W01)

What assumes a classic Stellar `G` account today, and the order to change it for passkey `C` accounts.
Read from source at `5d195ac`. No code changed, nothing run.

**Today no passkey path exists.** A search for `secp256r1`, `webauthn`, `passkey`, `SEP45` and `__check_auth`
across `crates`, `apps/web/src`, `contracts/stellar/*/src`, `spec` and `migrations` found nothing.

## Login and session

| Where | Assumption |
|---|---|
| `spec/openapi.yaml:31065`, `spec/domain-types.yaml:837` | `ProofKind` is `SEP10` or `SIWE` only |
| `crates/rail-common/src/wire.rs:165-169` | Same enum in Rust |
| `crates/api/src/auth.rs:1223-1233` | `SEP10` requires a `G` wallet |
| `crates/api/src/auth.rs:613-650` | Proof verification has two arms: SEP-10 and SIWE |
| `crates/api/src/identity_r3.rs:85, 127-146, 189-321` | SEP-10 builds and verifies with an ed25519 key and `MuxedAccount::Ed25519` |
| `crates/api/src/auth_r3.rs:24-34, 285, 396-399` | `SEP10` is the default kind; register and invite accept `G` only |
| `crates/api/src/org_r3.rs:213` | Member wallet must be `G` |
| `crates/api/src/treasury.rs:2631-2633` | `SEP10` account link requires `G` |
| `crates/api/src/suppliers.rs:960-970` | Stellar ownership proof is a raw ed25519 verify |
| `migrations/0001_foundation.sql:678` | `orb_challenge.kind IN ('SEP10','SIWE')` |
| `migrations/0003_r3_auth.sql:56-57` | `orb_challenge.format IN ('SEP10_XDR','SIWE_MESSAGE')` |
| `migrations/0003_r3_auth.sql:150, 168` | Link challenge ties `stellar:testnet` to `SEP10` |
| `crates/api/src/pg.rs:1718-1719, 2813-2814` | Kind-to-format mapping has two arms |
| `crates/sdk/src/lib.rs:2439-2442`, `crates/sdk/src/r3.rs:306, 356` | Rust SDK knows two kinds, sends `SEP10` |
| `packages/sdk/src/r3.ts:162-175, 485, 507` | TS SDK types and defaults `kind` to `SEP10` |

## Roles, payees and beneficiaries

| Where | Assumption |
|---|---|
| `crates/api/src/treasury.rs:2362-2368` | Treasury admins and operators must be `G` |
| `crates/api/src/main.rs:745-808` | Admins, operators and approvers must be `G` |
| `crates/api/src/pg.rs:52-90, 159-162` | Finalized `CREATE_TREASURY` drops non-`G` admins and operators |
| `crates/api/src/intents.rs:299` | Beneficiary must be `G` (check which route before changing) |
| `crates/api/src/suppliers.rs:645` | Stellar payee must be `G` |
| `crates/api/src/b01.rs:652` | Session wallet must be `G` |
| `crates/api/src/b08.rs:1426` | Derives an ed25519 key from an address |
| `migrations/0023_r4_b08_c04.sql:33, 63` | `destination` and `signer` are `G` only |

## Signing, fee source and reconciliation

| Where | Assumption |
|---|---|
| `crates/api/src/prep_r3.rs:118-135` | Signed envelope is verified against one `G` signer |
| `crates/api/src/prep_r3.rs:669` | Preparation signer must be `G` |
| `crates/api/src/prep_r3.rs:1055-1060, 1085` | Transaction source account, fee payer and operator argument are the same `G` |
| `crates/api/src/rails.rs:1153, 1346, 1376, 1424, 1491` | Builders set the signer as ed25519 `source_account` |
| `crates/api/src/rails.rs:909` | Accepts `SourceAccount` credentials for the signer |
| `crates/api/src/proposer_auth.rs:115-200` | Proposer auth entry is `{public_key, signature}` from ed25519 |
| `crates/indexer/src/daemon.rs:1714-1720, 1880-1892` | A submission matches only if the envelope source equals the signer. A relayed `C` transaction would read as `Mismatch` |

The relayed case is the largest change. A `C` account cannot be a transaction source.
Signer, fee payer and source become three separate fields.

## Web and wallets

| Where | Assumption |
|---|---|
| `apps/web/src/wallet.ts:111-142, 166` | `C` is rejected: "cannot serve as human wallet login signers" |
| `apps/web/src/wallet.ts:685-692` | Prepared signer must be `G` |
| `apps/web/src/wallet-controller.ts:217-228` | Connector offers `signTransaction`, `signMessage`, optional `signAuthEntry`; no capability list |
| `apps/web/src/wallet-controller.ts:339-372` | Signed result is checked as an ed25519 transaction signature |
| `apps/web/src/session.ts:453-526, 1367-1431` | `kind` is `SEP10` or `SIWE`; link checks use the `G` validator |
| `apps/web/src/client.ts:2274-2275, 3872-3874` | Network alone picks `SEP10` or `SIWE` |
| `apps/web/src/client.ts:2590-2617, 4084-4094` | SEP-10 signs through Freighter-style `signMessage` or `signTransaction` |
| `apps/web/src/components/r3-funding-wizard.tsx:168` | Signer must start with `G`, length 56 |
| `apps/web/src/components/r3-org-panels.tsx:27-141` | Invite and register use SEP-10 signing |
| `apps/web/src/ui/views/accounts.tsx:68, 84, 340-430` | Stellar means `startsWith("G")`; copy says single-key SEP-10 |
| `apps/web/src/ui/views/onboarding.tsx:58, 116-272, 603` | Same `G` checks; connects with `SEP10` |
| `apps/web/src/ui/views/new-policy.tsx:9-10` | Separate `G` and `G`-or-`C` patterns |
| `apps/web/src/controls.tsx:934-963, 1463` | Login is `SEP10`; active address must start with `G` |

## Already accepts `C`

- Columns `wallet`, `contract`, `address`, `beneficiary`, `signer` in `migrations/0001_foundation.sql:22-340` allow `G`, `C` or `0x`.
- `crates/domain/src/intent.rs:286-301`, `crates/agent/src/lib.rs:814`, `crates/api/src/b06.rs:117-118`, `apps/web/src/client.ts:536`.
- Treasury policy uses `require_auth` on `Address` (`contracts/stellar/treasury-policy/src/storage.rs:817-818`), which works for contract accounts. No contract change is expected. This is unproven until W07 runs it.

## Change order

1. **Spec first.** Add the `SEP45` proof kind and account type to `spec/`; regenerate types and both SDKs. This is sealed-spec work and needs the owner's approval.
2. **Migration.** Widen the `kind` and `format` checks. Add passkey credential and signer tables. Keep existing rows valid.
3. **Account contract (W05).** Choose a maintained, reviewed Stellar smart account. Record its WASM hash and factory.
4. **Login (W07 gate 1).** SEP-45 challenge and verify beside SEP-10. Keep `G` paths unchanged.
5. **Role and payee checks.** Replace `G`-only checks with one typed `G`-or-`C` check, per field, only where the flow can sign as `C`.
6. **Submission.** Split signer, source and fee payer in preparation, verification and builders.
7. **Indexer.** Attribute by verified auth entry and prepared digest, not by source account alone.
8. **Web.** Add connector capabilities (W03), then enrollment (W04) behind a flag.
9. **Recovery and rollout (W06, W08).** Second authenticator, rotation, separate flags.

Do not relax `apps/web/src/wallet.ts:128` before step 4. Without SEP-45 a `C` login has no verifier.

Not covered: wallet-kit internals, `crates/indexer` event attribution beyond the source check, and E2E fixtures.
