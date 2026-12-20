# Orbitra Product Overview

Orbitra is policy-controlled cross-chain treasury and settlement infrastructure. It is not a bridge aggregator. It sits on top of existing bridges (Circle CCTP V2, LayerZero OFT V2, Axelar ITS) and adds the parts a treasury team actually needs: enforceable spending rules, exact-intent approvals, lifecycle tracking, and bounded recovery when a destination action fails.

Status: public testnet prototype (Stellar Testnet and Ethereum Sepolia), unaudited, test assets only. See [LIMITATIONS](LIMITATIONS.md).

## The 30-second version

- A transfer arriving is not the same as a business outcome succeeding. Orbitra tracks both.
- Spending rules (asset, route, beneficiary, caps, fee ceilings, approvers) live in a Soroban contract on Stellar, not only in a UI.
- Every dispatch is bound to one exact intent digest that human approvers sign. Changing the amount, route, beneficiary or action invalidates the approval.
- AI agents may propose bounded intents. They cannot spend. See [AGENT_DELEGATION](AGENT_DELEGATION.md).
- If a supported destination action fails after funds arrive, the funds sit in a segregated claim that the named beneficiary can retry or reclaim. See [RECOVERY](RECOVERY.md).

## Who it is for

| Persona | Job |
| :--- | :--- |
| Treasury administrator | Define and activate policies, approve intents, pause, revoke |
| Finance operator | Create intents, track settlement, reconcile |
| Auditor (read-only) | Inspect ledger, audit events, evidence |
| Integration developer | Use the REST API or SDKs to create and track intents |
| Delegated agent | Propose bounded intents under an on-chain grant |

Illustrative customer types (no committed customers are claimed): DAOs, fintech liquidity teams, DeFi protocol treasuries, businesses paying cross-chain suppliers. See [USE_CASES](USE_CASES.md).

## What exists today (main branch)

| Capability | Contract | API | Web app | SDK | Live testnet proof |
| :--- | :--- | :--- | :--- | :--- | :--- |
| Policy activation, versioning, revoke, pause | Yes (`treasury-policy`) | Yes | Yes | Yes | L01, L05 |
| Agent grants (delegate/remove) | Yes | Yes | Yes (agents page) | Yes | Covered in policy tests |
| Exact-intent approvals and reservations | Yes | Yes | Yes | Yes | L03, L04 |
| Outbound CCTP V2 USDC with destination action | Yes (rail + `OrbitraVault`) | Yes | Yes | Yes | L03 |
| Destination retry and reclaim | Yes (`OrbitraVault`) | Yes | Yes (recovery page) | Yes | L04 |
| Inbound CCTP V2 USDC funding (assisted) | Yes | Yes | Yes | Yes | L02 |
| Outbound LayerZero OFT V2 (ORBLZ) | Yes | Yes | Yes | Yes | L06 |
| Outbound Axelar ITS (ORBAX) | Yes | Yes | Yes | Yes | L07 |
| Ledger, audit events, reports, timelines | n/a | Yes | Yes | Yes | L08 |
| Agent proposals | n/a (planner in `crates/agent`) | Yes | Yes | Yes | Unit tests only |

"Live testnet proof" refers to `evidence/lead/live/L01..L08.json` and the transaction links in the [README](../README.md). Local verification and live verification are different levels; see [TESTING](TESTING.md).

## What is not in scope

- Mainnet, real funds, audited contracts.
- Reversing a finalized bridge transfer. Recovery applies only to funds received into Orbitra's destination vault.
- Autonomous agent spending.
- Recovery on LayerZero, Axelar, or inbound CCTP routes.
- An Orbitra CLI. The repository has none; use the API, SDKs, the `examples/` clients, or the `stellar` CLI and Foundry for direct contract calls.

## R3 integration status (`main`)

R3 work has merged into `main` and runs on `https://orbitra.zerovant-labs.tech`: SEP-10/SIWE auth, organization registration and single-use invitations, Soroban `CreateContractV2` isolated deployment builder, and top-left `/app` wallet selection (narrowed `SE-R3-01`). Partial live evidence (`L-R3-01`, `L-R3-02`, `L-R3-08`) is recorded while full `L-R3-01..L-R3-13` verification remains `PENDING`; see [proof-index.md](hackathon/proof-index.md) and [ROADMAP](ROADMAP.md).

## Where to go next

[USER_GUIDE](USER_GUIDE.md), [TREASURY_POLICIES](TREASURY_POLICIES.md), [SUPPORTED_ROUTES](SUPPORTED_ROUTES.md), [SETTLEMENT](SETTLEMENT.md), [ARCHITECTURE](ARCHITECTURE.md), [INTEGRATION](INTEGRATION.md), [DEMO](DEMO.md), [SECURITY](SECURITY.md). The canonical API contract is [spec/openapi.yaml](../spec/openapi.yaml).
