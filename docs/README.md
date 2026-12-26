# Tallyrail documentation

Tallyrail is policy-controlled, recoverable cross-chain treasury settlement on Stellar Testnet and Ethereum Sepolia. It runs on testnet and is not audited; see [Limitations](LIMITATIONS.md).

![Tallyrail](assets/hero/tallyrail-hero.svg)

## Product demo preview

Walkthrough (`2:45`, 1080p, light theme, machine voice and `.srt` captions), recorded 2026-12-24 from a local build in testnet mode: the policy preview (simulated), the signed-in workspace, then recorded testnet transfers, a reclaim, and the explorers.

<p align="center">
<a href="assets/demo/Orbitra-Product-Demo.mp4" title="Open full 1080p narrated demo video">
  <img src="assets/demo/orbitra-demo-preview.gif" alt="Tallyrail product demo animated preview" width="100%">
</a>
</p>

- **Video file:** [Orbitra-Product-Demo.mp4](assets/demo/Orbitra-Product-Demo.mp4) ([direct raw download](https://github.com/Zerovant-Labs/orbitra/raw/main/docs/assets/demo/Orbitra-Product-Demo.mp4))
- **Subtitles:** [Orbitra-Product-Demo.srt](assets/demo/Orbitra-Product-Demo.srt)

Full Orbit demo (`2:46`, 1080p, dark theme, machine voice, burned-in and `.srt` captions), recorded 2026-12-26 on local testnet instances. Signed-in screens show real testnet records, signed in with a scripted wallet; the policy walkthrough is simulated; the settlement case is a recorded replay.

- **Full Orbit MP4:** [assets/demo/Orbitra-Full-Orbit-Demo.mp4](assets/demo/Orbitra-Full-Orbit-Demo.mp4) ([direct raw download](https://github.com/Zerovant-Labs/orbitra/raw/main/docs/assets/demo/Orbitra-Full-Orbit-Demo.mp4))
- **Subtitles (`.srt`):** [assets/demo/Orbitra-Full-Orbit-Demo.srt](assets/demo/Orbitra-Full-Orbit-Demo.srt)

## Reading order

1. [Interactive demo](https://orbitra.zerovant-labs.tech/demo) and [demo guide](DEMO.md) - inspect recorded testnet transactions without a funded wallet; fixture replay is labelled separately.
2. [Product overview](PRODUCT.md) and [use cases](USE_CASES.md) - what Tallyrail is, who it is for and what has been validated.
3. [Built with Stellar](../README.md#built-with-stellar) - concrete technologies and implementation paths.
4. [Architecture](ARCHITECTURE.md) - components and trust boundaries.
5. [Treasury policies](TREASURY_POLICIES.md) and [Agent delegation](AGENT_DELEGATION.md) - how movement is controlled.
6. [Settlement](SETTLEMENT.md) and [Recovery](RECOVERY.md) - delivered versus completed, and what happens on failure.
7. [Supported routes](SUPPORTED_ROUTES.md) - the four routes and their evidence.
8. [Security](SECURITY.md) and [Limitations](LIMITATIONS.md) - what is and is not claimed.

## Getting Started

| Page | Description |
| :--- | :--- |
| [Introduction](getting-started/overview.md) | Short overview of Tallyrail. |
| [Quickstart](getting-started/quickstart.md) | First API calls against a local or testnet stack. |
| [Testnet setup](getting-started/testnet-setup.md) | Accounts, assets and configuration for testnet. |
| [User guide](USER_GUIDE.md) | Step-by-step workflow and which surface (UI, API, SDK, contract) does what. |
| [FAQ](faq.md) | Common questions. |
| [Portal home](index.md) | Entry page of the documentation portal. |

## Product

| Page | Description |
| :--- | :--- |
| [Product overview](PRODUCT.md) | Positioning, capabilities and boundaries. |
| [Use cases](USE_CASES.md) | Seven workflows with controls and implementation limits. |
| [Treasury concepts](concepts/treasury.md) | Treasuries, accounts and authority. |
| [Policy concepts](concepts/policies.md) | Spending policy summary and worked example. |
| [Treasury policies](TREASURY_POLICIES.md) | Every policy field, lifecycle and error code. |
| [Agents and authorization](concepts/agents-and-authorization.md) | Planner and grant summary. |
| [Agent delegation](AGENT_DELEGATION.md) | Grants, proposals and exact-intent approval. |

## Settlement

| Page | Description |
| :--- | :--- |
| [Supported routes](SUPPORTED_ROUTES.md) | Directional route matrix and evidence. |
| [Route capabilities](reference/route-capabilities.md) | Portal route reference. |
| [Integrations overview](integrations/overview.md) | Providers at a glance. |
| [Circle CCTP V2](integrations/cctp.md) | USDC routes, hook format and fees. |
| [LayerZero OFT V2](integrations/layerzero.md) | `ORBLZ` outbound transfer. |
| [Axelar ITS](integrations/axelar.md) | `ORBAX` outbound transfer. |
| [Intent lifecycle](concepts/intent-lifecycle.md) | Intent states from draft to terminal. |
| [Settlement](SETTLEMENT.md) | State machine, delivery versus settlement, reconciliation. |
| [Settlement and recovery concepts](concepts/settlement-and-recovery.md) | Vault claim summary. |
| [Recovery](RECOVERY.md) | Retry, reclaim, timelock and replay protection. |
| [Public settlement receipt](SETTLEMENT_RECEIPT.md) | Read-only receipt and deposit preflight contract. Checked locally, not on the public site. |
| [Full Orbit disclosure](FULL_ORBIT_DISCLOSURE.md) | Event facts and what changed since the earlier snapshot. |
| [Money, fees and finality](concepts/money-fees-and-finality.md) | Atomic units, precision and fee rules. |

## Developers

| Page | Description |
| :--- | :--- |
| [Architecture](ARCHITECTURE.md) | Diagrams of components, flows and indexing. |
| [Integration](INTEGRATION.md) | API, SDKs, examples and contract entrypoints. |
| [API reference](developers/api-reference.md) | REST operations under `/api/v1`. |
| [SDKs](developers/sdk.md) | TypeScript and Rust SDK usage. |
| [Examples](developers/examples.md) | Runnable client examples. |
| [Events and webhooks](developers/events-webhooks.md) | Event schemas and webhook status. |
| [Errors](developers/errors.md) | Stable error codes. |
| [Wallets](integrations/wallets.md) | Wallet and signing flows. |
| [Contract addresses](reference/contract-addresses.md) | Deployed testnet contracts. |
| [Local development](operators/local-development.md) | Run the stack locally. |
| [Deployment](operators/deployment.md) | Operator deployment notes. |
| [Monitoring and recovery](operators/monitoring-and-recovery.md) | Operations and incident handling. |

## Trust & Verification

| Page | Description |
| :--- | :--- |
| [Security](SECURITY.md) | Authority model and trust assumptions. |
| [Trust model](security/trust-model.md) | Portal trust-model summary. |
| [Security limitations](security/limitations.md) | Portal limitations summary. |
| [Limitations](LIMITATIONS.md) | Verified boundaries and deployed contract facts. |
| [Release evidence](reference/release-evidence.md) | Live proofs `L01`-`L08`. |
| [Testing](TESTING.md) | Verification commands and evidence scope. |
| [Web verification record](testing/web-verification.md) | What was tested on testnet, results, hashes and how to rerun. |

## Resources

| Page | Description |
| :--- | :--- |
| [Demo guide](DEMO.md) | Reproducible walk-through. |
| [Roadmap](ROADMAP.md) | Shipped, in-flight and hypothetical work. |
| [Glossary](GLOSSARY.md) | Term definitions. |
| [Assets](assets/README.md) | Visual asset inventory and design rules. |
| [Contributing](../CONTRIBUTING.md) | How to contribute. |
| [Security policy](../SECURITY.md) | Vulnerability disclosure. |
| [Changelog](../CHANGELOG.md) | Change history. |

Back to the [repository README](../README.md).
