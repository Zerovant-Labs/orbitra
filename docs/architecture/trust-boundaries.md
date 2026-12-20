# Trust Boundaries

> **Environment and status:** Testnet-only (`stellar:testnet` and Sepolia `eip155:11155111`). Unaudited. Test assets only (`USDC` testnet, `ORBLZ`, `ORBAX`). No external security audit has been performed.

Orbitra assumes the browser, API process, indexer, and external relayers are distinct failure and trust zones. On-chain authority lives in Soroban and Sepolia contracts, not in API session state or frontend role gating.

## Boundary Diagram

```mermaid
flowchart TD
  subgraph b1["Boundary 1: Untrusted Client & Wallets"]
    ui["Browser UI (apps/web)"]
    sw["Stellar Wallets (Freighter / xBull / Hana / Albedo)"]
    ew["EVM Wallets (EIP-6963 / EIP-1193)"]
  end

  subgraph b2["Boundary 2: Edge Proxy"]
    proxy["Next.js /api/v1/[...path] (64 KiB cap, 15s timeout)"]
  end

  subgraph b3["Boundary 3: Backend & Database"]
    api["crates/api (orbitra non-root unit)"]
    idx["crates/indexer (SET LOCAL ROLE orbitra_runtime)"]
    db[("PostgreSQL (orbitra_app, FORCE RLS via orbitra.org)")]
  end

  subgraph b4["Boundary 4: On-Chain Policy & Adapters"]
    tp["TreasuryPolicy (admins / operators / rails disjoint)"]
    rails["rail-cctp / rail-layerzero / rail-axelar"]
    evm["OrbitraVault / ReferenceDeposit / OrbitraTestOFT / ORBAX"]
  end

  subgraph b5["Boundary 5: External Protocol Trust"]
    circle["Circle Attesters & USDC Issuer (CCTP d27 / d0)"]
    lz["LayerZero DVNs, Peers & Executor (40600 -> 40161)"]
    ax["Axelar Amplifier, ITS Hub & Token Managers (stellar-2026-q1-2)"]
  end

  ui --> sw
  ui --> ew
  ui -->|"HTTPS Cookie Session"| proxy
  proxy -->|"Validated Path & Body"| api
  api -->|"Tenant-scoped SQL"| db
  idx -->|"Advisory lock 7421901"| db
  sw -->|"User-signed Soroban Tx"| tp
  ew -->|"User-signed Sepolia Tx"| evm
  tp -->|"Dispatched Intent"| rails
  rails --> circle
  rails --> lz
  rails --> ax
  circle --> evm
  lz --> evm
  ax --> evm
  idx -.->|"Read-only RPC + Status API"| circle
  idx -.->|"Read-only RPC + Status API"| lz
  idx -.->|"Read-only RPC + Status API"| ax
```

## Authorization Layers

### Backend and Session Roles

`orb_user` restricts users to 6 roles: `ADMIN`, `OPERATOR`, `AUDITOR`, `DEVELOPER`, `AGENT`, and `PUBLIC`. Sessions (`orb_session`) store only a `token_hash` (64-hex-char digest) and revocation state; challenges (`orb_challenge`) track `SEP10` or `SIWE` single-use nonces (`used boolean`).

### On-Chain Authority (`TreasuryPolicy`)

Enforced directly inside [lib.rs](../../contracts/stellar/treasury-policy/src/lib.rs):
- `__constructor` enforces non-empty, unique sets for `admins`, `operators`, and `rails`, and rejects any overlap across those three sets (`ensure_disjoint`).
- `delegate` rejects any `grant.agent` that belongs to `admins`, `operators`, or the contract itself. An agent is not an administrator or operator.
- `approve` requires `admin` in `admins` AND `rules.approvers`, calls `backend.require_auth(&admin)`, and rejects `admin == intent.proposer`.
- `reserve` skips `approver == intent.proposer` when tallying `valid_approvals >= rules.threshold`, and requires `operator` in `operators`.
- `approve_funding` marks `funding_used = true` so the digest cannot be reused for an outbound `approve` or `reserve`.
- `void` requires an `admin` and only accepts `OUTCOME_HELD` or approval-bearing `OUTCOME_ABSENT`.
- `expire` is permissionless only once `now > hold.deadline` and `status == OUTCOME_HELD`, releasing the held budget and extending the nonce TTL.
- `TESTNET` backend API identity is never on-chain authority by itself; transactions require wallet signatures matching the contract's `require_auth` rules.

### Database Tenant Isolation

All 34 tables in [0001_foundation.sql](../../migrations/0001_foundation.sql) enable and force PostgreSQL Row Level Security (`ENABLE ROW LEVEL SECURITY` and `FORCE ROW LEVEL SECURITY`) against `nullif(current_setting('orbitra.org', true), '')::uuid`.

- 31 core tables specify explicit `USING (...) WITH CHECK (...)` on policy `tenant`.
- 3 auth/evidence tables (`orb_challenge`, `orb_preparation`, `orb_fact_link`) specify `USING (...)` only (PostgreSQL applies the `USING` predicate to writes when `WITH CHECK` is omitted).
- Runtime DB access runs as `orbitra_app` (`NOSUPERUSER`, `NOBYPASSRLS`), and the indexer sets `SET LOCAL ROLE orbitra_runtime`.
- `orb_webhook_subscription` and `orb_delivery_attempt` carry no `GRANT` to `orbitra_runtime`, matching the intentionally absent P-tier webhook routes (HTTP `404`).

## Hardened Controls vs Pending R3 Security Work

### Landed Controls (Verified in R3 Baseline Delta)

- `ORBITRA-LOCAL-PROOF-V1` is rejected when `mode != Mode::Local` (`crates/api/src/auth.rs`, `crates/api/src/treasury.rs`).
- `reclaim_intent` removed the `!claim_beneficiary.starts_with("0x")` bypass (`crates/api/src/intents.rs`).
- Reports redact `__Host-orbitra=` and `orbitra_session=` cookie values (`crates/api/src/reports.rs`).
- Next.js proxy enforces a 64 KiB body cap, 15s upstream timeout, `204`/`304` handling, and path traversal rejection.
- Indexer uses `pg_advisory_lock(7421901)`, `SET LOCAL ROLE orbitra_runtime`, `DAEMON_MAX_ATTEMPTS = 8` dead-lettering, and balanced double-entry ledger checks.
- Soroban RPC submission in `TESTNET` uses real `sendTransaction` in `apps/web/src/client.ts` instead of returning a stub preparation digest.
- VPS runs non-root `orbitra` systemd units, `NOSUPERUSER`/`NOBYPASSRLS` PostgreSQL role `orbitra_app`, and daily checksummed backups.
- Local contract source adds `UsedDigest(BytesN<32>)` with TTL extension on Stellar rail contracts and `processedNonces[srcEid][sender][nonce]` on `OrbitraTestOFT.sol`. Note that live R2.1 Stellar rail addresses still run prior bytecode.

### Pending R3 Security Gaps (Not Yet Closed)

- **Auth cryptography (`ADR-R3-01`):** `crates/api` lacks live SEP-10 XDR Ed25519 verification and EIP-4361 SIWE EIP-191 secp256k1 recovery; `random_32` in `auth.rs` still uses `RandomState` instead of OS CSPRNG (`getrandom`).
- **Fail-closed origin (`ADR-R3-03`):** `from_testnet_env` in `auth.rs` defaults missing `ORBITRA_ORIGIN` to `http://localhost:3000`.
- **Browser state hygiene (`ADR-R3-03`):** `client.ts` still populates fixture arrays in `TESTNET` initial state and spreads `sessionStorage` (`orbitra.local.workspace.v1`).
- **Synthetic strings in treasury flow:** `crates/api/src/treasury.rs` still emits synthetic `derive_contract_strkey` and `XDR:*` strings on several paths; Soroban rail contracts bind a single `treasury` in `__constructor` (`ADR-R3-02` proposes isolated instances per treasury under a new R3 epoch).
- **Real health lag metrics:** `crates/api/src/health.rs` hardcodes `indexer_lag_secs: 0` and `cursor_gap_detected: false`.
- **Persistence ordering:** `persist_after_mutation` still mutates in-memory state before completing the PostgreSQL write.
- **Multi-wallet client integration (`ADR-R3-04`):** Stellar Wallets Kit `2.8.0` and EIP-6963/EIP-1193 adapters are pending live browser signing verification. WalletConnect QR is not shipped (owner-approved scope exception).

## Replay, Precision, and Finality Rules

- **Nonce and digest replay:** `TreasuryPolicy` records `nonce` and `outcome` on-chain; `orb_intent` enforces `UNIQUE (org_id, digest)`, `UNIQUE (org_id, quote_id)`, and `UNIQUE (org_id, treasury_id, nonce)`; `orb_preparation` enforces `UNIQUE (network, signer, nonce) WHERE NOT closed`; `orb_provider_message` enforces `UNIQUE (route, message_key)`.
- **Precision boundaries:** `USDC` (`7` -> `6` or `6` -> `7`) and `ORBLZ` (`7` -> `6`) reject seventh-digit dust instead of rounding silently. `ORBAX` uses `6` -> `6` exact. Web UI enforcement across all assets is pending `ADR-R3-06`.
- **Finality criteria:** Stellar requires a successful closed ledger. Sepolia requires a canonical finalized block. CCTP V2 requires Circle Standard finality (`>= 2000`).
- **No automatic fallback:** Once a source transaction is dispatched on a rail, Orbitra does not retry on another provider automatically. Remediation is operator-initiated on the same message only.

## External Provider Trust Assumptions

| Provider | Routes | External Trust Assumptions | Recovery Boundary |
| --- | --- | --- | --- |
| `CCTP_V2` | `cctp-stellar-sepolia-usdc-v1`, `cctp-sepolia-stellar-usdc-v1` | Circle attesters and USDC issuer; `TokenMessengerMinter`, `MessageTransmitter`, and `CctpForwarder` contracts | Escrow reclaim (`86,400s` timelock) applies only to `ReferenceDeposit` on `cctp-stellar-sepolia-usdc-v1`. Inbound route has `recovery: false`. |
| `LZ_OFT_V2` | `oft-stellar-sepolia-orblz-v1` | Configured DVNs, OFT peers, send/receive libraries, and executor | `recovery: false`; operator same-message remediation only. |
| `AXELAR_ITS` | `its-stellar-sepolia-orbax-v1` | Axelar Amplifier, ITS Hub (hub mode only), gateway, gas service, and token managers | `recovery: false`; operator same-message remediation only. |

## Related Documents

- [system.md](./system.md)
- [contract-interfaces.md](./contract-interfaces.md)
- [data-model.md](./data-model.md)
- [decisions.md](./decisions.md)
