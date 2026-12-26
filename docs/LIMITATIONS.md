# Known Limitations and Verification Boundaries

Orbitra is built for cross-chain treasury workflows between Stellar Testnet and Ethereum Sepolia. Test assets only, not audited.

## 1. Live Testnet Deployment and Verification Boundary (`TESTNET` vs `LOCAL`)

- **Live TESTNET instance (`ORBITRA_MODE=TESTNET`, R2.1 contracts below; newer revisions not verified there):** Public deployment is running at [orbitra.zerovant-labs.tech](https://orbitra.zerovant-labs.tech) (`orbitra.79-137-204-191.nip.io` 301-redirects here) with `orbitra-api`, `orbitra-web`, `orbitra-indexer`, and PostgreSQL 17 configured against `config/testnet.r2.1.manifest.json`.
- **Deployed Testnet Contracts (dated R2.1 set; the repository manifest now names newer CCTP, LayerZero and Axelar sets, see [current addresses](reference/contract-addresses.md#current-manifest-2026-12-24)):**
  - Soroban `TreasuryPolicy`: [`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`](https://stellar.expert/explorer/testnet/contract/CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ) (`pin_wasm` WASM hash `3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f`, in-place upgrade [`f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2`](https://stellar.expert/explorer/testnet/tx/f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2), `set_rails` [`e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2`](https://stellar.expert/explorer/testnet/tx/e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2))
  - Soroban `RailCctp`: [`CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T`](https://stellar.expert/explorer/testnet/contract/CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T)
  - Soroban `RailLayerzero`: [`CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR`](https://stellar.expert/explorer/testnet/contract/CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR) (`ORBLZ` SAC [`CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO`](https://stellar.expert/explorer/testnet/contract/CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO))
  - Soroban `RailAxelar`: [`CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE`](https://stellar.expert/explorer/testnet/contract/CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE) (`ORBAX` ITS [`CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4`](https://stellar.expert/explorer/testnet/contract/CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4))
  - Sepolia `OrbitraVault`: [`0x1324eE360C5e0B18fc793DE9712F3266447Da7BA`](https://sepolia.etherscan.io/address/0x1324eE360C5e0B18fc793DE9712F3266447Da7BA)
  - Sepolia `ReferenceDeposit`: [`0x2A4951dec50691aCe423b828eDeA7bb190838F7d`](https://sepolia.etherscan.io/address/0x2A4951dec50691aCe423b828eDeA7bb190838F7d)
  - Sepolia `OrbitraTestOFT`: [`0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342`](https://sepolia.etherscan.io/address/0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342)
  - Sepolia `ORBAX` `InterchainToken`: [`0xd1b6312217c8ce503be60a067a3b70a663941d8a`](https://sepolia.etherscan.io/address/0xd1b6312217c8ce503be60a067a3b70a663941d8a)
- **Live Verified Executions (`Circle CCTP V2`, `LayerZero OFT V2`, `Axelar ITS`):**
  - `L02` Sepolia -> Stellar USDC inbound mint: burn [`0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e`](https://sepolia.etherscan.io/tx/0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e) -> `mint_and_forward` [`3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc`](https://stellar.expert/explorer/testnet/tx/3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc); Fast Transfer burn [`0x880219d93b6e2f02b3ea83417363349d2df709a2ed7c1b25775e951e34105148`](https://sepolia.etherscan.io/tx/0x880219d93b6e2f02b3ea83417363349d2df709a2ed7c1b25775e951e34105148) -> [`4f3db6847737caf30be3cddeea7683cfe9f79cd162590cef6da96a4501d51763`](https://stellar.expert/explorer/testnet/tx/4f3db6847737caf30be3cddeea7683cfe9f79cd162590cef6da96a4501d51763).
  - `L03` Outbound `COMPLETED` (`1.0000000 USDC`): Stellar dispatch [`fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a`](https://stellar.expert/explorer/testnet/tx/fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a) -> Sepolia `receiveCctp` [`0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e`](https://sepolia.etherscan.io/tx/0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e) -> `execute` [`0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1`](https://sepolia.etherscan.io/tx/0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1) -> `withdraw` [`0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f`](https://sepolia.etherscan.io/tx/0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f).
  - `L04` Over-cap recovery `RECLAIMED` (`2.0000000 USDC`): Stellar dispatch [`dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7`](https://stellar.expert/explorer/testnet/tx/dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7) -> Sepolia `receiveCctp` [`0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf`](https://sepolia.etherscan.io/tx/0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf) -> `execute` rejected to `RECOVERABLE` [`0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832`](https://sepolia.etherscan.io/tx/0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832) -> beneficiary `reclaim` [`0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc`](https://sepolia.etherscan.io/tx/0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc).
  - `L06` LayerZero OFT V2 (`0.1000000 ORBLZ` = `1000000` Stellar atomic -> `100000` Sepolia atomic minted): Stellar dispatch [`8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28`](https://stellar.expert/explorer/testnet/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28) -> LayerZero Scan `DELIVERED` [`8b1691b3...`](https://testnet.layerzeroscan.com/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28) -> Sepolia Executor `lzReceive` [`0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8`](https://sepolia.etherscan.io/tx/0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8).
  - `L07` Axelar ITS (`1.000000 ORBAX` burned -> `1000000` minted, `tokenId` `0x665fee1f4ee6f3ddfe9ac78dd75886d1e4b48b066698602295e10dfbfe5e144c`): Stellar dispatch [`a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8`](https://stellar.expert/explorer/testnet/tx/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8) -> Axelarscan 2-hop Hub relay [`a1210f8e...`](https://testnet.axelarscan.io/gmp/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8) -> Sepolia mint [`0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3`](https://sepolia.etherscan.io/tx/0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3).
  - `L05` negative enforcement (read-only Soroban simulations + L1 `FAILED` reverts): three read-only Soroban simulations (`--send=no`, zero broadcast) against active `Policy(4)` at ledger `6317915` (`approve(gross=40000001)` -> `Contract, #6` Amount dust; `approve(minimum=50000 < 100000)` -> `Contract, #7` Budget; `reserve(gross=40000000 unapproved)` -> `Contract, #8` Approval; none tests `per_intent` cap), paired with duplicate `OrbitraVault.receiveCctp` [`0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4`](https://sepolia.etherscan.io/tx/0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4) and non-endpoint `OrbitraTestOFT.lzReceive` [`0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299`](https://sepolia.etherscan.io/tx/0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299) L1 reverts (`status 0x0`).
- **Route Prerequisites and Precision Notes:**
  - `oft-stellar-sepolia-orblz-v1` uses `DEFAULT_LZ_RECEIVE_GAS = 800_000` (quoted `1_822_946` stroops XLM) so LayerZero Executors cover Sepolia cold storage allocation (`~588k-606k` gas) autonomously.
  - `its-stellar-sepolia-orbax-v1` relays via the two-hop Axelar Hub path (`stellar-2026-q1-2 -> axelar -> ethereum-sepolia`) and encodes `SendToHub` payloads directly through `@stellar/stellar-sdk` / `rail-axelar`.
- **Offline CI Verification (`ORBITRA_MODE=LOCAL`):** All 15 Rust workspace crates, 4 Soroban `wasm32v1-none` contracts, Foundry Solidity suites (`tests/e02`, `tests/e04`), PostgreSQL 17 schema + forced RLS + backup/restore parity, TypeScript/Rust SDK parity, and Next.js Playwright checks execute against frozen local fixtures and loopback HTTP mocks.

## 2. Route and Recovery Boundaries

- **Conditional recovery only:** Destination reclaim and retry apply exclusively to outbound Circle CCTP transfers with `ACTION = REFERENCE_DEPOSIT` (`TRANSFER_AND_ACTION`, domain `27 -> 0`) executed through `OrbitraVault.sol` and `ReferenceDeposit.sol`.
- **Linked beneficiary (API rule):** a live `REFERENCE_DEPOSIT` pays only a Sepolia wallet the organization linked by SIWE, checked at quote, intent, approval, reservation and dispatch. A funded claim is never gated. The contract itself checks only the policy allow list.
- **Approval limits:** the contract's `approve` does not check the per-payment, daily or exposure limits; `reserve` does. The API also refuses the approval itself over any of them, or under a policy that is no longer active.
- **Rail replay guards:** the newer `RailCctp`, `RailLayerzero` and `RailAxelar` keep their own replay key per intent digest. The refusal is covered by contract tests, not by an on-chain run. The R2.1 rails are unchanged; the R2.1 LayerZero rail relies on its treasury to refuse a second dispatch.
- **Single-winner recovery:** A downstream `ReferenceDeposit` call that reverts makes the claim `RECOVERABLE` at once. A claim still `FUNDED` becomes eligible at `fundedAt + 86400` seconds. The designated beneficiary can retry, or take one exact `reclaim` from `OrbitraVault`.
- **Non-recoverable `TRANSFER` routes:** Standard bridge transfers - inbound Circle CCTP (`0 -> 27`), LayerZero V2 OFT (`ORBLZ`, EID `40600 -> 40161`), and Axelar ITS (`ORBAX`, `stellar-2026-q1-2 -> ethereum-sepolia`) - do not support vault reclaim once the source dispatch transaction commits.
- **Precision rules:** Stellar uses 7 decimal stroops (`10^-7`), whereas EVM USDC and bridge contracts use 6 decimals (`10^-6`). Outbound Stellar -> Sepolia amounts must satisfy `gross % 10 == 0`; sub-unit dust is rejected pre-dispatch.

## 3. Authority and Security Scope

- **No autonomous agent spend:** Delegated agent runtimes (`crates/agent`) can only propose bounded intents within active grants. Every dispatch requires human approval over exact `BoundIntent::digest` and on-chain verification by `treasury-policy`.
- **Off-chain database non-authoritative:** PostgreSQL 17 with forced RLS tracks accounting reservations, projections, and reconciliation state, and never authorizes token movement on-chain.
- **No independent audit or mainnet support:** Mainnet deployment, real-value stablecoins, and arbitrary smart contract custody are excluded.

## 4. R4 Work

R4 code is not released and has no independent review. Testnet records are limited ([version matrix](VERSIONS.md)). The first is a CLI run:

- One CCTP round trip between Stellar testnet and Sepolia on 2026-12-23 (source `5567fe0`) with new contracts ([record](../evidence/e01/testnet/cctp-live.md)): 1 USDC executed and withdrawn, 2 USDC rejected for capacity and reclaimed, 2 USDC sent back to Stellar. Refusals were simulations only.
- Contracts were driven by CLI. The API, indexer and web app were not in that run. That was true on 2026-12-23. The manifest now names the web-run CCTP set.
- Admin and operator are single local keys (1-of-1).
- Not proven by that run: LayerZero, Axelar, fast finality, a non-zero CCTP fee, the 24h timeout reclaim, pause during flight.
- An [upgrade and rollback rehearsal](../evidence/e01/testnet/upgrade-rehearsal.md) used one admin key and an instance with no activated policy, holds or claims.

The web app, API and indexer were then run on testnet on 2026-12-23 to 2026-12-24 ([web verification record](testing/web-verification.md)). Limits of that run:

- A scripted wallet signed with CLI keys. No real browser extension was used.
- The first Sepolia to Stellar run (`4399e07c`) needed a CLI mint and a reset in a database copy. A later run (`b6ddb1f8`) completed from the web with neither. Its build SHA is not recorded.
- Recovery retry ran once (intent `9981df96`) and was refused again by the same capacity. It ran on a second API and indexer built from the fix merged in PR 49. The record does not say whether the web or a direct call submitted it.
- The web on `main` (`6f08401`) reads the vault claim only from `NEXT_PUBLIC_ORBITRA_VAULT_ADDRESS`, so for a treasury with its own vault it misses a capacity rejection and the timelock. `integration/full-orbit` reads the treasury's own vault and offers no retry or reclaim when that read fails. It infers a capacity rejection from vault state. Seen in a local signed-in browser with a scripted wallet on 2026-12-25; not deployed.
- Web CCTP rail setup and webhook delivery were not exercised live. The inbound double-burn guard refused a second prepare in a 2026-12-25 run ([record](testing/web-verification.md#capacity-gate-recovery-and-inbound-resubmit-2026-12-25-scripted-wallet)); it is per intent and cannot see other intents or outside signers.
- LayerZero and Axelar were blocked in that run. On 2026-12-25 and 2026-12-26 one transfer on each completed from the web on new rails, on a local instance with a scripted wallet ([record](testing/web-verification.md#layerzero-and-axelar-in-the-web-app-2026-12-25-and-2026-12-26-utc)). One Axelar intent stays `RECONCILIATION_REQUIRED` and the app cannot close it. The Axelar `commandId` comes from Axelarscan. Intent V2 is not used by the API or web.
- A web-created treasury needs its own Sepolia vault pair and CCTP rail ([script](../scripts/testnet/README.md#cctp-rail-for-a-web-created-treasury)).
- One Sepolia address links to only one organization. Address links made before migration `0034` must be relinked before retry or reclaim.

Per-area gaps are in the [Roadmap](ROADMAP.md). Cross-cutting limits:

- No example has run on a clean host. Sandbox isolation is not verified.
- The indexer opens a recovery claim from the vault's finalized `Rejected` event, or, for the 24h timeout, from `claims(digest)` at the finalized block. A finalized `Applied` event moves the intent to `COMPLETED` when the amount matches (`55440ee`); a finalized `Reclaimed` event moves it to `RECLAIMED` (`613e756`). Rejection, web reclaim and one retry ran live; the 24h timeout did not.
- The indexer writes balance observations for enabled bound accounts about every 30 seconds, USDC only. Rows are never pruned; the API loads only the newest per account and asset. The Stellar balance is read at the latest ledger.
- CCTP burn observation cannot see outflows made by signers outside Orbitra preparations. Without a pre-burn snapshot it stays pending.
- Webhooks are delivered at least once to verified HTTPS endpoints, one request at a time, only when `ORBITRA_WEBHOOK_SECRET_KEY` is set. Tested against a local test double only; no external endpoint has received one.
- Migration `0029` erases plaintext webhook secrets and disables those endpoints. Register them again.

## 5. Audit finding dispositions

Source: a static read of `AUD-01` to `AUD-42` on 2026-12-23, plus the fixes merged into `main` by PR 42 and PR 43. The read ran no tests and is not an independent review. "Fixed" means fixed on `main`, not verified on a deployed instance.

| ID | Severity | Status | Note |
| :--- | :--- | :--- | :--- |
| `AUD-14` | High | Fixed (`0430f82`) | Human intents bind the zero grant; contract test added. Intents stored with the old grant must be created again. |
| `AUD-03` | Medium | Fixed (`0430f82`) | A refused ledger posting stops the cancel or quarantines the preparation. |
| `AUD-04`, `AUD-05` | Medium | Fixed (`e8c492d`) | Web follows all ledger and audit pages; CSV and JSONL return all rows. |
| `AUD-08` | Medium | Fixed (`4213d2d`, `0b85d5c`) | R3 verifier checks transaction hashes on testnet and matches sender, contract, amount and recipient where the record states them. ORBAX Stellar amounts are not checked. |
| `AUD-09` | Medium | Index added, records missing (`4213d2d`) | `evidence/r3/index.json` has no records. |
| `AUD-19`, `AUD-20` | Medium | Fixed (`e8c492d`) | A never-run indexer is not ready; an unprobed route is unavailable. |
| `AUD-21` | - | Fixed (`e0f08f7`) | Status page reports only observed health. |
| `AUD-32` | Medium | Fixed (`0430f82`, `cd4939e`) | Unreadable values error instead of binding zero; a missing reference deposit address fails closed. |
| `AUD-11` | Medium | Open | Rail receipt type has no finality, state or event ID. |
| `AUD-13` | Medium | Fixed (`8391a1e`, `08540e8`, `ed5a0b5`) | Agent proposals need an active policy that allows them. The deficit is now the target minus the observed destination balance and committed inbound. Inbound CCTP delegations are refused. The proposed amount is bounded by the delegation cap, source balance less holds, and the policy per-intent, daily and exposure limits. Proposals need fresh observations, which the indexer writes for USDC only. |
| `AUD-17` | Medium | Fixed (`8391a1e`) | Balances and the planner share one in-flight set; the planner also counts held reservations and `RetryPending`. |
| `AUD-18` | Medium | Partly fixed (`cd4939e`) | A stale or unreadable balance observation denies with `BALANCE_STALE`. In `TESTNET` mode a missing USDC observation also denies with `BALANCE_STALE`. A missing observation still passes for other assets, which the indexer does not observe, and in `LOCAL` mode, which has no indexer. |
| `AUD-29`, `AUD-30` | Medium | Fixed (`cd4939e`) | CCTP and OFT outbound minimums are in 6-decimal message units; a preparation whose digest differs from the approved one returns 409. Policies and intents stored with 7-decimal minimums must be created again. The inbound CCTP quote minimum is now in 7-decimal Stellar units (`e4b2096`); it was 10x too weak. Inbound quotes and intents stored with the old minimum keep the weak guard and must be created again. The new-policy form shows `minimum` in the route's destination decimals (`227501a`). Not run against a deployed contract. |
| `AUD-34` | Medium | Accepted limitation (owner decision) | Funding approval is single-admin, with no threshold or on-chain amount binding. The approval moves no tokens and reserves nothing. |
| `AUD-42` | Medium | Open | Live proofs still bind to commit `563cc69`. |
| `AUD-12` | Low | Fixed in the indexer (`9be3b4d`) | One source transaction backs one intent across routes. No database constraint, so writes outside the indexer are not guarded. |
| `AUD-01` | Low | Partly fixed (`8f885df`, `9f6af16`) | The indexer opens a `LEDGER_UNBALANCED` incident for an overdrawn `held`, `transit`, `fees`, `deposit`, `beneficiary`, `claim` or `discrepancy` bucket. `free` is not checked, because no production path posts its debit side. A closed incident reopens when a newer entry drains the same bucket. The API only lists incident records: it cannot assign or resolve them. Settlement `reconcile()` still runs only in tests. |
| `AUD-07` | Low | Fixed | New API and indexer ledger entry IDs are random. The `orbitra-settlement` library still derives IDs for deterministic replay; the API and indexer do not persist or export them. Existing rows keep their old IDs. |
| `AUD-25` | Low | Fixed (`297e6fd`) | The planner denies a snapshot with no agent identity. |
| `AUD-24` | Low | Partly fixed | The API holds a 30 s lease from stored proposals, per process. API instances do not share it. The planner crate still needs the caller's saved proposals. |
| `AUD-27` | Low | Fixed (`8391a1e`) | The decision snapshot binds actor, intent, account, route, asset, action, balance observation, spend totals and reasons. Quote snapshots carry no actor or intent ID. |
| `AUD-31` | Low | By design | Outside strict live mode a failed preparation falls back to the local simulation; `TESTNET` returns 503 when a preparation yields nothing. |
| All other IDs | - | No defect found in the static read | Coverage checks were shallow for `AUD-06`, `AUD-10`, `AUD-15`, `AUD-16`, `AUD-23`, `AUD-33` and `AUD-39`. |
