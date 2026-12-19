# Roadmap

This roadmap separates what is shipped, what is in flight, and what is a hypothesis. Nothing here is a commitment, and no mainnet or real-funds use is authorized.

## Shipped on main (testnet prototype)

- Soroban `TreasuryPolicy` with versioned policies, grants, exact-intent approvals, reservations, pause, revoke, admin-gated `pin_wasm`/`upgrade`/`rollback`.
- Rails: Circle CCTP V2 (outbound with destination action, inbound assisted funding), LayerZero OFT V2 (ORBLZ), Axelar ITS (ORBAX).
- Sepolia `OrbitraVault` and `ReferenceDeposit` with retry and reclaim.
- Axum API, indexer, PostgreSQL 17 schema with forced RLS, TypeScript and Rust SDKs, deterministic agent planner, Next.js web app and docs portal.
- Live evidence L01-L08 (see [README](../README.md), [TESTING](TESTING.md)).

## In flight (not on main)

On the `integration/r3` branch, unmerged and unreleased: browser wallet signing (SWK and EIP-6963), SEP-10 and SIWE auth verification, organization registration and invitations, backend broadcast relay, additional migrations and evidence tooling. Until merged and verified it is not documented as a feature.

## Candidate next steps (hypotheses)

1. Recovery beyond the reference vault: a documented, tested pattern for customer-supplied destination actions.
2. Policy model extensions: multiple assets per policy, outstanding-exposure release, percentage fee caps (today the exposure ceiling is cumulative and fee caps are absolute).
3. Autonomous bounded execution only where an enforceable delegated-authorization mechanism is validated; today agents only propose.
4. More routes and chains, each with its own capability and evidence entry.
5. Operational hardening: monitoring, alerting, backup drills, rate limits.
6. Publishing SDKs after namespace verification (currently private).

## Mainnet readiness gates (all required, none started)

- Independent security audit of contracts and backend.
- Legal and regulatory review and user disclosures.
- Key management and signer governance beyond a single testnet admin key (L01 limitation).
- Load testing and verified recovery drills.
- Explicit founder approval. Mainnet funds are prohibited until then.

See [LIMITATIONS](LIMITATIONS.md) and [SECURITY](SECURITY.md) for current boundaries.
