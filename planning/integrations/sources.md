# Official evidence register · 2026-12-15
Access date applies to all rows, including attempted reads. Documentation establishes interfaces, never current reachability. Moving and inaccessible references need the proofs in assumptions-and-blockers.md. Record release SHA, bytecode and retrieval date for changed deployments.

| ID | URL | Section or pin | Claim and limitation |
|---|---|---|---|
| C1 | https://developers.circle.com/cctp/references/stellar | V2 forwarding and precision | G/M/C StrKey hook, six vs seven, decoded address fields nullable |
| C2 | https://developers.circle.com/cctp/references/stellar-contracts | Testnet addresses and interfaces | domain 27 messenger, transmitter, forwarder |
| C3 | https://developers.circle.com/cctp/references/contract-addresses | Testnet EVM | Sepolia domain 0 endpoints |
| C4 | https://developers.circle.com/stablecoins/usdc-contract-addresses | Testnet USDC | issuer and ERC20 |
| C5 | https://developers.circle.com/cctp/references/technical-guide | V2 message layout | caller, sender, executed fee and hook |
| C6 | https://developers.circle.com/cctp/concepts/fees | fee calculation | quote fees and verify minimum at burn |
| C7 | https://developers.circle.com/cctp/concepts/finality-and-block-confirmations | Standard Transfer | threshold 2000, no latency promise |
| C8 | https://github.com/circlefin/stellar-cctp/commit/45746f2c803198bc6cd586475eb3c925f12bb488 | release-2026-06-18T213546 | pin source for comparison with network WASM |
| C9 | https://github.com/circlefin/stellar-cctp/blob/master/contracts/token-messenger-minter-v2/src/contract.rs | deposit_for_burn_with_hook | moving source, compare release before freeze |
| C10 | https://github.com/circlefin/stellar-cctp/blob/master/contracts/token-messenger-minter-v2/src/deposit.rs | deposit_for_burn_impl | local units, conversion, caller as sender, same comparison required |
| L1 | https://docs.layerzero.network/v2/developers/stellar/oft/overview | V2 LockUnlock | SAC lock and OFT fees, no pathway proof |
| L2 | https://docs.layerzero.network/v2/developers/stellar/oapp/overview | peer wiring | 32 byte peer, simulator and CLI caveat |
| L3 | https://docs.layerzero.network/v2/deployments/chains/stellar-testnet | testnet registry | use L7 keyed response for values |
| L4 | https://docs.layerzero.network/v2/deployments/chains/sepolia | Sepolia registry | use L7 keyed response for values |
| L5 | https://github.com/LayerZero-Labs/monorepo-external/tree/4a46c30bad146cdcb437220c6e2ca735b826bec5/apps/oft-app/contracts/stellar/oft-core | OFT Core | immutable source, checked directory license, transitive review pending |
| L6 | https://docs.layerzero.network/v2/developers/evm/oft/quickstart | EVM OFT | token debit and credit mechanism |
| L7 | https://metadata.layerzero-api.com/v1/metadata/deployments | `stellar-testnet` and `sepolia-testnet`, version 2, 2026-12-16 IST | EIDs and addresses, separate path and service proof required |
| A1 | https://docs.axelar.dev/its/integrations/stellar/intro | Stellar ITS | chain name, token IDs, address encoding, SDK 25 |
| A2 | https://docs.axelar.dev/its/integrations/stellar/its-tokens | deploy and send | remote deployment, obtain address from token ID |
| A3 | https://docs.axelar.dev/its/integrations/stellar/its-contracts | ITS contract reference | client methods, verify deployment ABI |
| A4 | https://raw.githubusercontent.com/axelarnetwork/axelar-contract-deployments/main/axelar-chains-config/info/testnet.json | chains.stellar-2026-q1-2 and ethereum-sepolia | mutable addresses, recheck reset and pin commit |
| A5 | https://docs.axelar.dev/gmp/integrations/stellar/intro | gateway, XLM, gas service | underlying messaging only |
| A6 | https://docs.axelar.dev/gmp/track-and-recover/recover-transactions | recovery | provider investigation separate from beneficiary rights |
| S1 | https://developers.stellar.org/docs/build/guides/transactions/signing-soroban-invocations | signed invocation | simulation, wallet auth tree |
| S2 | https://developers.stellar.org/docs/data/apis/rpc/api-reference/methods/getEvents | history window | durable ingestion required |
| S3 | https://developers.stellar.org/docs/build/guides/storage/use-persistent | persistent storage | balances and durable keys |
| S4 | https://developers.stellar.org/docs/build/security-docs/threat-modeling/threat-modeling-how-to | threat modeling | trust boundary review |
| S5 | https://github.com/stellar/stellar-protocol/blob/master/ecosystem/sep-0010.md | SEP-10 | challenge verification, pin revision |
| S6 | https://github.com/stellar/rs-soroban-sdk/releases/tag/v25.3.0 | release 25.3.0 | SDK compatibility candidate |
| S7 | https://github.com/stellar/stellar-cli/releases | 30.0.1 | compatibility with pinned SDK needs rehearsal |
| S8 | https://github.com/stellar/js-stellar-sdk/releases | v17.5.0 | JS integration candidate |
| S9 | https://github.com/stellar/freighter/releases | 5.54.0 | extension release, connector proof pending |
| V1 | https://ethereum.org/developers/docs/apis/json-rpc/ | block parameters | finalized block tag |
| V2 | https://eips.ethereum.org/EIPS/eip-4361 | SIWE | EVM proof of control |
| V3 | https://eips.ethereum.org/EIPS/eip-1193 | EIP-1193 | provider request and change events |
| G1 | https://git-scm.com/docs/git-worktree | add | worktree isolation |
| G2 | https://docs.github.com/en/pull-requests/how-tos/merge-and-close-pull-requests/troubleshooting-required-status-checks | skipped workflows | required status must terminate |
| G3 | https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows | pull_request and workflow_dispatch | explicit activity and default branch workflow |
| G4 | https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches | access | validate plan and branch rules |
| G5 | https://cli.github.com/manual/gh_pr_merge | match-head-commit | pin reviewed head |
| G6 | https://cli.github.com/manual/gh_workflow_run | ref | dispatch trusted workflow |
| G7 | https://cli.github.com/manual/gh_repo_create | public | owner-authorized repository creation |
| B1 | https://docs.rs/axum/0.8.9/axum/ | 0.8.9 | routing and extractors |
| B2 | https://docs.rs/sqlx/0.9.0/sqlx/ | 0.9.0 | database driver |
| B3 | https://www.postgresql.org/docs/17/ddl-rowsecurity.html | 17 RLS | ownership exceptions require separate roles |
| B4 | https://www.postgresql.org/docs/17/transaction-iso.html | serializable | retry transaction on serialization failure |
| B5 | https://nextjs.org/docs/app/guides/self-hosting | 16.5.1 | reverse proxy and serving |
| B6 | https://openapi-ts.dev/introduction | 7.x | OpenAPI 3.1 types |
| B7 | https://github.com/rust-lang/rust/releases/tag/1.100.1 | 1.100.1 | compiler release |
| B8 | https://docs.docker.com/compose/how-tos/startup-order/ | service health | wait for readiness |
| B9 | https://caddyserver.com/docs/automatic-https | automatic HTTPS | DNS prerequisites |
| H1 | https://dorahacks.io/hackathon/stellar-hacks-full-orbit/rules | December 9 rules supplied by founder | direct access unavailable, countdown unconfirmed |
| H2 | https://www.risein.com/programs/stellar-hacks-full-orbit | event dates | December 14–29, no authoritative cutoff |
| H3 | https://dorahacks.io/hackathon/stellar-hacks-full-orbit/ideas | ideas | inaccessible, no score assumption |
| H4 | https://dorahacks.io/hackathon/stellar-hacks-full-orbit | details | inaccessible, confirm submission fields |

## Additional supporting checks
On 2026-12-15 the [Circle V2 messages reference](https://developers.circle.com/api-reference/cctp/all/get-messages-v2) exposed the Iris sandbox endpoint. The tagged external tools in dependency-versions.yaml include their release URLs. The [Host A review](../execution/host-a-g0-review.md) records the successful LayerZero metadata and on-chain readbacks, deployed ABI inspection and DoraHacks access limit. The enabled route manifest requires Orbitra live transfer evidence and approval.
