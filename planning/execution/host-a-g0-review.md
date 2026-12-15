# Host A G0 review · 16 December 2026 IST

**Decision requested after blocker closure. G0 is blocked. G1 and H0 are not started.** This is a local review of planning commit `8957cd7da3ae6e3a6852622cdc88bd363b801ebc` plus the changes sealed by the adjacent planning manifest. It carries no approval or start signal. The target remains three actual testnet token movements: CCTP USDC, LayerZero ORBLZ and Axelar ORBAX.

## Founder scope decision

On 16 December 2026 IST, the founder authorized leaving the requested authenticated DoraHacks rules, submission form, exact cutoff and time zone, entrant eligibility and authorized public contact out of the Host A prerequisite. B05 is waived. The December 28 IST readiness target is internal. This decision applies to the organizer and entrant-information checks.

## Repository

GitHub returned `PUBLIC`, default branch `main` and viewer permission `ADMIN` after the founder updated visibility. The rulesets endpoint returned an empty collection. The classic main protection endpoint returned 404 `Branch not protected`. Previously both returned 403 while private. The Actions permissions endpoint returned `enabled=true`, `allowed_actions=all`. The pushed tree contains the mandate and planning bundle. The founder's visibility change is the only observed publication change. GitHub readbacks cover these eleven refs and Git advertised the same SHAs before the visibility change.

| Ref | Verified SHA |
|---|---|
| `main` | `8957cd7da3ae6e3a6852622cdc88bd363b801ebc` |
| `integration/v2` | same SHA |
| `control/handoff` | same SHA |
| `work/e01-policy` | same SHA |
| `work/e02-settlement` | same SHA |
| `work/e03-cctp` | same SHA |
| `work/e04-layerzero` | same SHA |
| `work/e05-axelar` | same SHA |
| `work/e06-backend` | same SHA |
| `work/e07-agent-sdk` | same SHA |
| `work/e08-web-docs` | same SHA |

All branch protection flags were false. The approved Host A workflow will protect stable and integration refs and use a signed control history. Recheck organization maintainers and write-capable CODEOWNERS before applying rules. Branch protections are available on public GitHub Free repositories. [GitHub protected branches](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches).

Before further publication, Gitleaks 8.24.3 scanned all local ref history (one commit) and the planning directory with full redaction and returned zero findings. Manual scope inspection covered tracked paths and public-facing docs. The current repository includes architecture, role and operational planning material. Publish operator credentials, signing fingerprint distribution and private evidence only through the access-controlled channel specified in the handoff. The checksum manifest includes the planning review.

## Route feasibility

### Circle CCTP · B01

Circle documents Stellar Testnet domain 27, Ethereum Sepolia domain 0 and the addresses in both registry rows. Using Stellar RPC `getLedgerEntries` at ledger 6267287, Host A fetched each contract instance and its live WASM by hash. SHA-256 of each WASM matched the ledger hash.

| Stellar contract | Observed SHA-256 |
|---|---|
| TokenMessengerMinter | `a04c09f4bf064cfafb7e4e931752de15a216af1d59373bdd9d53908e7d29a9fe` |
| MessageTransmitter | `8927f7389410044b35b1d3d0d7d42ea4ed0677dea18cb1bd89be4a980566c614` |
| CctpForwarder | `caa4d100b5d102c07db3ff08d4c53f1f89562e8bbbf45e8bab593b1d99c1dec5` |

Deployed Soroban spec confirms `deposit_for_burn_with_hook` takes nine arguments and returns unit, `receive_message(Address,Bytes,Bytes)` returns bool and `mint_and_forward(Bytes,Bytes)` returns unit. The pinned C8 burn and forward signatures match. The pinned Stellar burn path uses SAC `transfer_from` with the messenger as spender. The updated CCTP spec binds a current-ledger allowance to the exact gross within treasury dispatch and requires zero remaining allowance on commit. All three deployed WASM files declare Rust 1.94.0 and Soroban SDK 23.5.3 as upstream build metadata. The C8 release manifest authenticates the SBOM digest and does not list deployed WASM hashes. Obtain provider provenance or reproduce the selected release build before marking comparison complete. [Circle Stellar registry and interfaces](https://developers.circle.com/cctp/references/stellar-contracts), [Circle release](https://github.com/circlefin/stellar-cctp/releases/tag/release-2026-06-18T213546).

Unsigned getter simulations at Stellar ledger 6267333 verified the SHA-derived test USDC SAC `CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA` from the registered issuer and passphrase, and returned matching Sepolia remote messenger bytes and a zero local minimum for gross 1.0000000 USDC. At Sepolia finalized block `0xbc5d0b`, two RPCs agreed on block hash `0x7aaf719c677d87343316ffbe2e206c5be48a46291cd00a99d8789418eb20601f`. Sepolia's messenger returned the raw Stellar messenger ID for domain 27. Test USDC returned decimals 6. Iris returned zero Standard minimum fee in both directions at the captured instant. Requote before each send and enforce the on-chain floor. [Circle EVM registry](https://developers.circle.com/cctp/references/contract-addresses), [Circle fees](https://developers.circle.com/cctp/concepts/fees), [Circle Stellar precision and forwarding](https://developers.circle.com/cctp/references/stellar).

Historical source transaction `c5c44608c372a6da0d11428f6d2f269aa9032e069b27743f6305520cb2ea4dce` at Stellar ledger 6257317 produced a Circle message. Sandbox Iris returned complete status, CCTP version 2 and attestation bytes. The raw wire header and body versions were 1 with domains 27 → 0, executed finality 2000, canonical amount 1000000 and executed fee 0. The Iris response SHA-256 was `b9d2967a3eb2b18c353b51f8b6adefd3fa1c846e7dd99d37a79ddcb139ca35c0`. This historical public transfer supplies parser input. L02–L04 still require Orbitra transactions and separate receipt, action and reclaim proof. [Stellar source transaction](https://stellar.expert/explorer/testnet/tx/c5c44608c372a6da0d11428f6d2f269aa9032e069b27743f6305520cb2ea4dce), [Iris message API](https://developers.circle.com/api-reference/cctp/all/get-messages-v2).

### LayerZero OFT · B02

Full deployment metadata returned Stellar Testnet EID 40600 and Ethereum Sepolia V2 EID 40161. The stellar-testnet contribution is present in the unfiltered metadata response. The initial filtered deployments request omitted it. Use the two exact keys in the unfiltered result. SHA-256 of that response was `19a9de389c9ecd206ef64031fa0a3ae053ea7634347aa58465cb64952861c1fc`. Read-only contract checks confirmed both EIDs, local default send and receive libraries and their reciprocal directions. [LayerZero deployment metadata](https://metadata.layerzero-api.com/v1/metadata/deployments).

Stellar `is_supported_eid(40161)` returned true. Its send ULN required one confirmation and receive ULN required two. Both named the registered LayerZero Labs DVN `CB7EWGPRGD3R3CD2DIYIVXMOEFDINVBGBFFQLFMEMXFWJFJIMHA7ZLSA`. Sepolia send ULN required two and receive ULN one, each with its registered LayerZero Labs DVN `0x8eebf8b423b73bfca51a1db4b7354aa0bfca9193`. No optional DVNs were required on any surveyed default. Stellar's source executor resolved to `CCAVZ7ESAV3PDJ6PISRCXVZCXFFH4NGI7K7MVMZZDR33LC5AD3UPZATT` with maximum message size 10000 bytes. The endpoint, ULN and executor WASM hashes verified against live instances. At ledger 6267502 an unsigned endpoint quote using a fixture 40-byte OFT message, destination 40161, one Type 3 receive option for 200000 destination gas and zero destination value, returned 1822937 XLM stroops and zero ZRO. The simulated endpoint sender and receiver were fixtures. The retained Stellar RPC history at ledgers 6146861 through 6267820 contained one outbound packet from this endpoint. Both EIDs decoded to 40600. No Stellar-to-Sepolia packet was present in that window. Service readiness for the specified direction remains unconfirmed, and the new OFT pair and token transfer still need their own evidence. [LayerZero pathway and options documentation](https://docs.layerzero.network/v2/developers/evm/configuration/options).

Pinned OFT source at `4a46c30bad146cdcb437220c6e2ca735b826bec5`. The Stellar OFT, OFT Core and non-upgradeable EVM OFT directories carry MIT texts. Stellar OFT's upstream native fee path verifies the transfer source as fee payer. Require evidence that the reference pair and signer tree support a bounded, operator-funded XLM debit and correct refunds. Require current provider confirmation of verifier/execution service for the exact directional path, or independently verified recent destination execution evidence on that pathway together with a current quote. Capture the runtime pair wiring at deployment and prove actual lock and mint at L06. [Pinned Stellar OFT Core](https://github.com/LayerZero-Labs/monorepo-external/tree/4a46c30bad146cdcb437220c6e2ca735b826bec5/apps/oft-app/contracts/stellar/oft-core).

### Axelar ITS · B03

Deployment registry file last-change commit `69d8f0bc73b659a1c14442a03894378056669120`. Stellar trust getter returned true for the exact name `ethereum-sepolia` at ledger 6267333. Stellar ITS pointed to the documented Hub. Sepolia ITS `trustedAddress("stellar-2026-q1-2")` returned `hub` at the surveyed finalized block, and its `axelar` entry matched the same Hub address. The public testnet `estimateITSFee` call for `InterchainTransfer` returned two hops, `totalFee="817022"` in source XLM stroops and `isExpressSupported=false`. Response SHA-256 `e8192749a522a747fc4858c1cb1547055fe1e62b22338eb72852ef11b5c55c30`. [Axelar ITS Hub](https://docs.axelar.dev/its/how-it-works/its-hub), [Axelar fee API](https://docs.axelar.dev/gmp/gas/estimate-and-pay), [Axelar registry file](https://github.com/axelarnetwork/axelar-contract-deployments/blob/69d8f0bc73b659a1c14442a03894378056669120/axelar-chains-config/info/testnet.json).

The registry's Stellar ITS WASM hash differs from the deployed instance at the same address. Deployed contract spec exposes `is_trusted_chain`, `registered_token_address`, `deploy_interchain_token`, `deploy_remote_interchain_token` and `interchain_transfer`. The deployed ABI and published 2.1.1 client match the inspected positional parameters, the nested `Token {address: Address, amount: i128}` and `TokenMetadata {decimal: u32, name: String, symbol: String}` types, result arms and all 39 contract error discriminants. The deployed ABI lists `NativeInterchainToken=0`. The selected manager artifact, deployed provenance and complete refund and runtime conformance still need evidence. Crate archive SHA-256 `ced80602190e398367a64678f1aeda8ca934badcd6d11d0bded0f8f96c59ab7a`. It declares Soroban token SDK 25.3.0. The deployed code declares Soroban SDK 25.3.0 in its build metadata. Capture provider provenance, matched manager and operator funding and refund proof before enabling. [Axelar Stellar ITS docs](https://docs.axelar.dev/its/integrations/stellar/intro), [Published Axelar client](https://docs.rs/stellar-interchain-token-service/2.1.1/stellar_interchain_token_service/).

## Sepolia proxy implementation checks

At finalized block `0xbc5d48`, two RPCs agreed on hash `0x7765ef732a24e39825260514801d2084be35efe077b0cdf6ab5649545d9ee1aa`. EIP-1967 storage reads found the following implementation addresses and SHA-256 values of their runtime bytecode. The Axelar implementation address agrees with the published Sepolia registry. Circle source-to-runtime provenance remains part of B01.

| Contract | Implementation | SHA-256 |
|---|---|---|
| Circle messenger | `0xf80e9e448f9d8cbfc42703419d78fe36fc350b76` | `048b86a6663eaba9fb6936b827e8b5865ed32addb74f72d085a93bc1910283c3` |
| Circle transmitter | `0x0bf2a7bc86e37684d45281e6a101dd639e918223` | `b7b2a422acb8daa761be34977acc451fc3754cec19ec8e11d1cb572e3861307d` |
| Axelar ITS | `0x1b13a9baf8d3116c56ccdf3aa9049ad532a9c03d` | `95419122a9a2684624ee5b8aaf1b610de2d1aa415109db902b2c0dc9068c2870` |

## Completed checks and limits

| Check | Outcome |
|---|---|
| Planning structure | Python 3.14.4 with the four prescribed pinned libraries passed on the pushed snapshot and on the Host A review revision. Coverage includes 48 H and 3 P OpenAPI operations, 36 transitions, 34 H requirements and invariants, 123 test specifications, 195 exclusive files, an acyclic 71-node graph and nine CI decision cases. |
| Database | PostgreSQL 17.12 installed the canonical embedded SQL in a socket-only temporary cluster with `ON_ERROR_STOP=1`. All 34 tables had enabled and forced RLS. Restricted runtime role saw no tenant without context, saw only tenant A with its context, and received insufficient privilege on a cross-tenant insert. E06-A must still rehearse real migrations, transaction/replay cases and credentials. |
| Financial cross-review | Aligned lifetime exposure glossary, fixed worked examples against the 1.5 USDC reference capacity, and specified the vault timeout getter and authoritative finalized-clock proof. G0 still requires coherent provider fee authority and exact provider ABI fixtures. |
| Direct dependencies | Registry metadata verified Axum 0.8.9, SQLx 0.9.0, Soroban 25-series, Stellar CLI 30.0.1, four Axelar crate versions, Node-compatible Stellar SDK 17.5.0 and the current TS/web candidates. Observed local Rust 1.100.1, Node 22.22.0, pnpm 10.32.1, Git 2.56.1, gh 2.107.0, PostgreSQL 17.12 and Docker client 29.6.1. Proposed Soroban 25.3.0 as the common pin from the Axelar dependency and LayerZero caret constraint. |
| Rust dependency probe | A temporary exact-pin lock resolved 344 registry packages with declared licenses. Rust 1.100.1 passed locked offline `cargo check` for Axum 0.8.9, SQLx 0.9.0 with PostgreSQL/Tokio/migrate, Soroban 25.3.0 and Axelar ITS/client dependencies. A separate temporary contract-dependency graph passed locked `cargo check --target wasm32v1-none`. This checks dependencies and leaves the monorepo build for H0. Cargo reported a future-incompatibility warning for `proc-macro-error2` 2.0.1. The final lock and notice obligations, including Unicode-3.0 terms, remain under B04. |
| Frontend dependency probe | Temporary exact-pin npm resolution returned 145 dependency records, no missing license metadata and zero registry audit findings. Optional image-stack dependencies include LGPL-3.0-or-later licenses. Audit the actual pnpm deployment graph and distribution obligations before approving Apache-2.0 release artifacts. The temporary probe is neither a pnpm lock nor a product build. |
| CI policy | Checked documented workflow and required-status semantics. Matrix: no push event, cheap draft and synchronize classification, C0/C1 local review, approved C2 candidates get affected suites and terminal `orbitra-accept`, explicit batched G2–G6 dispatch, no live chain CI. Hosted PR tests, branch rules and classifier execution occur at H0/G1. [Required status checks](https://docs.github.com/en/pull-requests/how-tos/merge-and-close-pull-requests/troubleshooting-required-status-checks), [Workflow triggers](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow). |
| Organizer | Rise In confirms December 14–29 date range. Official DoraHacks rules request returned 405 on direct retrieval. The founder waived B05 collection and confirmation. [Rise In event page](https://www.risein.com/programs/stellar-hacks-full-orbit), [DoraHacks rules](https://dorahacks.io/hackathon/stellar-hacks-full-orbit/rules). |
| Infrastructure pins | Docker Hub returned immutable manifest index digests for Postgres, Node, Rust, Debian and Caddy. GitHub release metadata supplied the Linux amd64 and macOS arm64 Compose v5.6.0 asset SHA-256 values and immutable checkout and artifact upload Action commits. The H0 rehearsal will check the assembled Compose and CI setup. |
| H0 only | Compile and build matrix, generated binding drift, actual SQLx migrations, isolated worker clones, Compose configuration, and hosted CI experiments are pending. The original Host A CLI probe had no Compose plugin. No product scaffold or foundation commit exists. |

## Decision and next authorized steps

L0 owns B01, B04 and provider coordination for B02 and B03. The founder waived B05. Close B01–B04 and present the exact digest for the signed G0 decision covering scope, authority, license, three actual token transfers, schedule and lean CI. Record the authorized H0 publication and protection operations with the foundation review. H0 then generates the implementation SHA and eight SHA-bound prompts. G1 requires eight checkout-only acknowledgements, verification and an explicit signed release.
