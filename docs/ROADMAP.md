# Roadmap

This roadmap separates what is shipped, what is in flight, and what is a hypothesis. Nothing here is a commitment, and no mainnet or real-funds use is authorized.

## Shipped on main (testnet prototype)

- Soroban `TreasuryPolicy` with versioned policies, grants, exact-intent approvals, reservations, pause, revoke, admin-gated `pin_wasm`/`upgrade`/`rollback`.
- Rails: Circle CCTP V2 (outbound with destination action, inbound assisted funding), LayerZero OFT V2 (ORBLZ), Axelar ITS (ORBAX).
- Sepolia `OrbitraVault` and `ReferenceDeposit` with retry and reclaim.
- Axum API, indexer, PostgreSQL 17 schema with forced RLS, TypeScript and Rust SDKs, deterministic agent planner, Next.js web app and docs portal.
- Live evidence L01-L08 (see [README](../README.md), [TESTING](TESTING.md)).

## R3 release state (`main`, matrix verification in progress)

Merged into `main` and deployed at `https://orbitra.zerovant-labs.tech`: SEP-10 Ed25519 XDR and SIWE auth verification, organization registration and single-use invitations, `/app` workspace wallet picker (`Varial` formerly Freighter, `xBull`, `Hana`, `Albedo`, `LOBSTR`, lazy-loaded Stellar WalletConnect QR + desktop EIP-6963 under narrowed `SE-R3-01`), backend Soroban relay, `CreateContractV2` isolated deploy builder, migrations `0003..0006` (`38/38` forced-RLS tables), and `scripts/verify-evidence-r3.mjs`. Partial R3 live executions (`L-R3-01` org `R3 Live`, `L-R3-02` `946e0b47...`, `L-R3-08` `79380e93...`) are archived locally while full `L-R3-01..L-R3-13` matrix runs await completion.

## R4 local work (not released, not verified on testnet)

Every row is verified locally or with fixtures only. None has live proof, independent reproduction, human review or a signed-in browser walkthrough. External verification and operator trials are deferred (decision D-072). Source: `evidence/r4/tasks/*.json`.

| Area | App page | Not observed, blocked or missing |
|---|---|---|
| Governance | `/app/governance` | Changes are unsigned transactions, signed outside the app. Admin quorum, guardians, pauses and contract WASM read unknown. |
| Limits and holds | `/app/limits` | Only intents prepared through the service are counted, so sums are lower bounds. Rolling, weekly and monthly flags read unknown. |
| Risk | `/app/risk` | No live price provider or oracle. Source and key IDs are typed by hand. |
| Exposure, valuation, stress | `/app/exposure` | No valuation list. |
| Evidence and access | `/app/evidence` | Signing happens outside the app. The browser does not verify disclosed signatures. |
| Suppliers, invoices, ERP import | `/app/suppliers`, `/app/invoices`, `/app/enterprise` | Attachments get structural checks only, no antivirus. |
| Mandates and orders | `/app/mandates`, `/app/orders` | No list of mandates or orders. Freeze and mandate checks apply only when dispatch is prepared. |
| Inbound attribution | `/app/inbound` | No chain observer: inbound payments stay held. |
| Settlement plans | `/app/settlement` | No multi-leg contract and no leg observer: leg results never arrive. No list of plans. |
| Routing | `/app/routing` | Outcome counts only. Delivery time is not measured. |
| Qualifications | `/app/qualifications` | Blocked: no approved netting protocol (D-076) and no corridor evidence. No netting or atomic FX claim. |
| Agent tools, funding, forecasts | `/app/agent-tools`, `/app/funding`, `/app/forecasts` | Proposals and forecasts are advisory. |
| Webhooks | none | Signed delivery with 30-day retry and endpoint probe. Tested with a local double only; no external delivery proof. |
| Incidents | `/app/incidents` | Read-only list. No assign or resolve route. Not deployed. |

## Merged in PR 42 and PR 43 (deployment to the public host not recorded)

- Web: wallet-free `/judge` preview with a simulated guided journey and a historical L03/L04 panel, offline receipt bundle check at `/verify`, reordered homepage, status page that reports only observed health.
- API and indexer: audit fixes listed in [LIMITATIONS](LIMITATIONS.md#5-audit-finding-dispositions), and an indexer audit append race fix.
- Testnet: policy [deployment](../evidence/e01/testnet/deployment.md) and [upgrade rehearsal](../evidence/e01/testnet/upgrade-rehearsal.md); `sepolia-verify.sh` has prepare, broadcast and readback modes. One CCTP round trip in both directions with new contracts, by CLI ([record](../evidence/e01/testnet/cctp-live.md)).
- Passkeys: [inventory only](engineering/passkey-inventory.md). No passkey or SEP-45 code exists.

Next: run CCTP through the API, indexer and web app and move the manifest to the new contracts; prove LayerZero and Axelar; close the remaining audit findings.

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
