# Orbitra - Stellar Hacks: Full Orbit Package

Documentation package for the DoraHacks submission of **Orbitra** by **Zerovant Labs**.

## Event Facts (Verified 2026-12-19)

Source: [planning/r3/source-register.md](../../planning/r3/source-register.md)

- Event: DoraHacks `stellar-hacks-full-orbit` (Stellar Hacks: Full Orbit)
- Submissions open: `2026-12-14 08:00 UTC-8`
- Deadline: **`2026-12-29 12:00 PM UTC-8`**
- Judging rubric (100 points):
  - Working Product: `30` pts (tie-breaker)
  - Innovation: `25` pts
  - Market Fit: `25` pts
  - Code Quality: `20` pts
- Required submission artifacts noted in the source register: public open-source repository, clear README, and verifiable Stellar Testnet/Mainnet contract IDs and transaction hashes.

## Current Evidence Status

- **`HISTORICAL R2.1` (`L01`-`L08`):** `PASSED` on public testnets at commit `563cc69461721fc04ed391f0e806f5b3ff4a2f8f`, observed `2026-12-18T17:00:30Z`, bound to [config/testnet.manifest.json](../../config/testnet.manifest.json) (`specDigest`: `e031886a57b05f289cb1cb14c5596d9c3ff36b16d4f267c2b48fc416806cd691`).
- **Active branch (`integration/r3`):** Cut from `main` at `9dd6083` (PR #23 `d1656bf`, PR #24 `9dd6083`). See [planning/r3/BASELINE.md](../../planning/r3/BASELINE.md) for what changed after mandate baseline `91f2ac7` and what remains open.
- **Fresh R3 browser proofs (`L-R3-01`..`L-R3-13`):** **`PENDING`**. No fresh R3 browser wallet signing proof is claimed complete in this package.

## Key Disclosures

- **Public testnet only:** `stellar:testnet` and `eip155:11155111` (Ethereum Sepolia). Do not use real funds.
- **Unaudited:** Prototype software without an external security audit.
- **Test assets only:** Testnet `USDC`, test LayerZero OFT asset `ORBLZ`, and test Axelar ITS asset `ORBAX`.
- **WalletConnect / mobile QR scope exception (`ADR-R3-04`):** No Reown/WalletConnect `projectId` is available. Mobile QR signing is out of scope for R3 and is not advertised as supported.
- **One-way OFT and ITS routes:** No reverse Sepolia-to-Stellar route exists for `ORBLZ` (LayerZero OFT) or `ORBAX` (Axelar ITS).
- **Bounded recovery:** Reclaim applies only to eligible funded outbound Circle CCTP `ReferenceDeposit` settlements through `OrbitraVault` after destination action failure and the real `86400s` (24-hour) timelock. Inbound CCTP, LayerZero OFT, and Axelar ITS are `TRANSFER`-only with no reclaim path.
- **Single admin key on R2.1 contracts:** Shared `TreasuryPolicy` governance on the R2.1 deployment uses one test admin key. Dedicated per-treasury contract sets (`ADR-R3-02`) are proposed for R3 `W2` and are not yet deployed.

## Package Contents

| File | Purpose |
|---|---|
| [submission.md](submission.md) | DoraHacks submission copy, live endpoints, routes, disclosures, and pending fields |
| [judging-map.md](judging-map.md) | Rubric breakdown (100 pts) mapped to verified evidence and open R3 gaps |
| [proof-index.md](proof-index.md) | Contract addresses, `HISTORICAL R2.1` `L01`-`L08` hashes, and `PENDING` `L-R3-01`..`L-R3-13` table |
| [demo-script.md](demo-script.md) | Step-by-step live walkthrough script for judges and video capture |
| [presentation-outline.md](presentation-outline.md) | 10-slide deck structure without fabricated traction or metrics |
| [team-and-contributions.md](team-and-contributions.md) | Verified organization (`Zerovant Labs`) and repository technical tracks |
| [release-checklist.md](release-checklist.md) | Pre-deadline checks before `2026-12-29 12:00 PM UTC-8` |

## Primary Repository References

- [README.md](../../README.md)
- [config/testnet.manifest.json](../../config/testnet.manifest.json)
- [planning/r3/source-register.md](../../planning/r3/source-register.md)
- [planning/r3/BASELINE.md](../../planning/r3/BASELINE.md)
- [planning/r3/decisions.yaml](../../planning/r3/decisions.yaml)
- [docs/LIMITATIONS.md](../../docs/LIMITATIONS.md)
- [docs/TESTING.md](../../docs/TESTING.md)
- [spec/route-matrix.yaml](../../spec/route-matrix.yaml)
- [evidence/lead/live/L01.json](../../evidence/lead/live/L01.json) through [L08.json](../../evidence/lead/live/L08.json)
