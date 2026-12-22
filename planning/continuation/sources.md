# Evidence register · 2026-12-21

Original per-claim URLs, contract references, versions, licenses and uncertainties remain in [the recovered survey](source/opus/sources.md) and [the brief appendix](source/ORBITRA_COMPACT.md). Cross-check spec/route-matrix.yaml, config/testnet.manifest.json and docs/hackathon/proof-index.md. Preserve B01–B04 blockers. Do not copy upstream source. No testnet availability guarantee.

|Primary source|Use and verification limit|
|---|---|
|[Circle Stellar](https://developers.circle.com/cctp/references/stellar) and [contract interfaces](https://developers.circle.com/cctp/references/stellar-contracts)|Separate seven-decimal asset from six-decimal message. Reject dust locally. Both forwarder fields required. Hook typing does not prove downstream execution.|
|[LayerZero OFT](https://docs.layerzero.network/v2/developers/stellar/oft/overview) and [registry](https://metadata.layerzero-api.com/v1/metadata/deployments)|Test EIDs 40600 and 40161. Registry SHA-256 prefix c70e47d9c8e6031b rechecked. No fresh peer or fee proof.|
|[Axelar registry](https://github.com/axelarnetwork/axelar-contract-deployments/blob/69d8f0bc73b659a1c14442a03894378056669120/axelar-chains-config/info/testnet.json)|Pinned registry prefix 3fb9451c6ebc3d22 matched. ITS article inaccessible on repeat lookup, recheck reset, manager and executable.|
|[Stellar storage](https://developers.stellar.org/docs/build/guides/storage/choosing-the-right-storage)|Restore persistent state rather than infer absence. Obtain current network limits at simulation.|
|[PostgreSQL 17 isolation](https://www.postgresql.org/docs/17/transaction-iso.html) and [row security](https://www.postgresql.org/docs/17/ddl-rowsecurity.html)|Serializable retry and forced tenant isolation. Test actual database roles.|
|[Git ignored paths](https://git-scm.com/docs/gitignore) and [worktrees](https://git-scm.com/docs/git-worktree)|Use explicit local path tracking and separate working directories.|
|[GitHub triggers](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow) and [required checks](https://docs.github.com/en/pull-requests/how-tos/merge-and-close-pull-requests/troubleshooting-required-status-checks)|No push CI, always conclude final eligible PR gate. Verify actual protection separately.|
|[WCAG 2.2](https://www.w3.org/TR/WCAG22/)|AA review target, no conformance claim before manual and browser evidence.|

All ten named upstream files were retrieved again and matched recovered SHA-256 prefixes in order. Full immutable input links are S1–S10 in the brief. Supplemental ClearRail math, AegisFi parity, prova gate and SoroBox evidence tests were retrieved too. Their prefixes are f9b0b3c3d48f8936, ecde2ed946434899, 03b263344af64bf8 and 7980e76b913ecff8. No upstream suite execution implied.

|ID and digest prefix|Adopt, limit and decisive local check|
|---|---|
|S1 74b8ba9a12545773|Bind stable payment ID across issuer versions. Never equate evidence with goods delivery. V-EVD-06|
|S2 64740450e65f5a7e|Per-leg isolated credit, checked arithmetic only. Reject saturation and unproven forwarding. V-SET-06|
|S3 07205d43ad1932d3|Narrow protective authority, deny transfer rights. V-GOV-04|
|S4 6f87a15bb36f7ee3|Same preview and execution facts, abstain when stale. V-REL-07|
|S5 3f5e2af941921d38|Exact machine order, reject replay and changed payee. V-AGT-13|
|S6 7bf1db44ad7bc559|Compare reviewed fork state, uncovered remains unknown. V-REL-08|
|S7 0ccd749544ae8190|Minimize disclosure, no anonymity claim. V-EVD-13|
|S8 c636b80f28762dcc|Delayed outcomes inform advice only. V-LIQ-12|
|S9 ef1966f9ceeabd7c|Mandate-bound contributions and exact unused refunds. V-LIQ-04. Destination reclaim never restores source spend.|
|S10 f4ce4d470647f261|Separate domain failure from unavailable transport. V-REL-03|
