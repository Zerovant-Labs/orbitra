# Security Model

Tallyrail is an **testnet release that is not audited** on Stellar Testnet and Ethereum Sepolia. It handles test assets only. There is no mainnet deployment, no independent audit, and no support for real-value funds. Boundaries and open items are listed in [LIMITATIONS.md](LIMITATIONS.md). To report a vulnerability, follow the root [SECURITY.md](../SECURITY.md).

## Authority model

| Question | Answer |
|---|---|
| Who can spend? | Only transactions that `TreasuryPolicy` accepts. Reserve and dispatch require an operator signature and the exact approvals recorded on-chain. |
| Who approves? | Admins listed in the active policy's `approvers`, at least `threshold` of them, never the proposer. |
| Can the API or database spend? | No. They prepare transactions and display state. Wallets sign. |
| Can an agent spend? | No. An agent can only be granted the right to be the `proposer` of bounded intents (one route, one asset, a per-proposal cap, an expiry). Dispatch needs human approval and an operator. See [AGENT_DELEGATION.md](AGENT_DELEGATION.md). |
| Can an agent be an admin? | No. `delegate` rejects agents that are admins, operators or the contract itself. |

## On-chain versus off-chain

On-chain and authoritative:

- Policy versions and policy hash, grants and revocations, approvals, reservations, dispatch outcome, pause flag, daily/held/lifetime counters (`TreasuryPolicy`).
- Source execution (rail contracts) and destination receipt, claim state, reclaim (`OrbitraVault`, `ReferenceDeposit`, token contracts).

Off-chain and derived:

- API sessions, drafts, quotes, projections, ledger views, audit events, outbox jobs, reports (PostgreSQL 17).
- Planner output, balance observations and freshness.

A projection can be wrong or stale; it can never create spend permission or fabricate a receipt. Missing evidence is treated as unknown, not success.

## Intent binding and replay protection

- Approval is bound to a `BoundIntent` digest under domain tag `ORBITRA/INTENT/1`. The digest covers epoch, treasury, network, policy version and hash, proposer, grant, route, chain id, assets, gross, beneficiary, action, handler, minimum, fee cap, native cap, quote hash, nonce and deadline. Changing any field after approval fails verification without consuming the approval.
- Each intent has a unique nonce. A used nonce or a digest with an existing outcome returns `Replay`.
- Approvals expire at the intent deadline. A reservation must be dispatched before its deadline, and the deadline cannot pass the next UTC midnight; `expire` releases stale holds.
- Inbound funding approvals (`approve_funding`) are single use per digest.
- Destination: `OrbitraVault` tracks `usedNonce` and `usedDigest`, validates the 92-byte `ORB1` hook, and checks the actual token balance delta equals the expected net. A duplicate `receiveCctp` reverted on Sepolia (see the adversarial L1 evidence in the root [README](../README.md)).
- API: mutating calls need a session, a matching `X-Orbitra-CSRF` header and a UUID v4 `Idempotency-Key`. Organization-scoped row level security is enforced in PostgreSQL.

## Pause, revoke and expiry

- `set_pause` blocks `approve`, `approve_funding`, `reserve`, `dispatch` and `delegate`. It does not block `void` or `expire`, and it never touches destination claims in `OrbitraVault`.
- `revoke` marks a policy version revoked. Approvals and reservations against it are rejected. Funds already dispatched are not recalled.
- Grants can be removed by an admin. A removed or expired grant fails validation.

## Trust assumptions

| Party | What is trusted |
|---|---|
| Circle CCTP V2 and Iris | Burn and mint integrity and attestation correctness |
| LayerZero V2 endpoints and executor | Message delivery for the OFT route |
| Axelar gateway, ITS and hub | Message relay and token minting for ITS |
| Stellar and Sepolia RPC providers | Honest read responses used by the indexer and API. The indexer does not make a provider response authoritative over chain state |
| Operators and admins | Hold signing keys for the testnet deployment |

A failed destination action is not a reversed bridge transfer. Tallyrail can only return funds that arrived in its own vault claim. It cannot recover a message stuck inside a provider.

## Known security limitations

- **Single test admin key (L01).** The shared testnet `TreasuryPolicy` is governed by a single test admin key. This is acceptable for a public testnet demo only. Production would need multiple independent approvers and hardware or custody-grade key management.
- `admin` can `upgrade` and `rollback` the contract through `pin_wasm`. The upgrade path is admin-gated, not time-locked or multi-party.
- No external audit and no formal verification.
- `ReferenceDeposit` is a reference action, not a production integration.
- LayerZero and Axelar routes use purpose-built test assets (`ORBLZ`, `ORBAX`), not USDC.
- Recovery exists only for the CCTP outbound route with action `REFERENCE_DEPOSIT`.
- Webhooks are not enabled, so there is no webhook signing surface.

## Secrets handling

- No private keys, seed phrases or mnemonics are collected by the app. Users sign in their own wallets.
- Harness scripts read keys from environment variables or the `stellar keys` store, and these must never be committed. `.env.example` contains placeholders only.
- `scripts/scan-secrets.sh` (gitleaks) runs as part of release checks.
- Logs and API errors must not include secrets. Error envelopes carry a `traceId` instead of internals.
- Test funds only. Do not send real-value assets to any Tallyrail address.

## Web and API hardening in the repository

- Private response headers and a session cookie with idle and absolute expiry (`crates/api/src/auth.rs`).
- CSRF and origin checks, request body limits, and rate limits on auth.
- Security headers in `infra/web/headers.conf` and `infra/release/Caddyfile`.
- The web app runs small inline scripts before the bundle loads (theme selection and the preloader counter). The Content-Security-Policy in `infra/web/headers.conf` allows them through `script-src 'unsafe-inline'`; a stricter policy would need nonces or hashes for both.
- Risk-based CI classification (`scripts/classify.py`, `config/ci-risk.json`) treats `docs/**` and contracts as critical. See [TESTING.md](TESTING.md).

## Mainnet

Mainnet is out of scope. It would require an independent audit, legal review, multi-party key management, route-by-route re-verification and separate approval. See [ROADMAP.md](ROADMAP.md).
