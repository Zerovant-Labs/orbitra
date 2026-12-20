# Orbitra

Policy-controlled, recoverable cross-chain treasury settlement between Stellar Testnet and Ethereum Sepolia.

Orbitra separates agent proposal from admin approval and enforces budget limits, fee ceilings, replay protection, and bounded reclaim semantics across three independent cross-chain rails.

## Testnet Status: Historical R2.1 vs Active R3 (`main`)

- **Public Web & API:** [https://orbitra.zerovant-labs.tech](https://orbitra.zerovant-labs.tech) (`orbitra.79-137-204-191.nip.io` 301-redirects here; routes `/`, `/app`, `/status`, `/integrations`, `/demo`, `/docs`)
- **Status disclaimer:** Public testnet prototype; unaudited; test assets only (`USDC`, `ORBLZ`, `ORBAX`). No mainnet deployment or third-party security audit exists.
- **R3 deliverables integrated into `main` (live VPS deployed; full browser-wallet matrix `L-R3-01..L-R3-13` `PENDING` with partial `L-R3-01`, `L-R3-02`, and `L-R3-08` recorded on `2026-12-20`):**
  - Cryptographic wallet authentication via SEP-10 Ed25519 XDR (`Keypair.verify` + Rust) and EIP-4361 SIWE (EIP-191 low-S), OS CSPRNG nonces, rate limiting, and restart-safe PostgreSQL 17 session/challenge/invite tables (`migrations/0003..0006`, `38/38` forced-RLS tables).
  - Self-service organization registration (verified partial `L-R3-01`: org `R3 Live`), single-use expiring invitations (24h cap, `sha256` hash storage, plaintext shown once), organization switching with rotated CSRF token, and member listing (`/api/v1/auth/register/*`, `/api/v1/auth/invitations/*`, `/api/v1/auth/select-organization`, `/api/v1/organizations/{orgId}/*`).
  - Backend Soroban broadcast relay with single-use `LEASED` concurrency guard and `HTTP 502 SUBMISSION_UNKNOWN` lock (`/api/v1/preparations/{id}`, `/api/v1/preparations/{id}/broadcast`), plus Soroban RPC `simulateTransaction` builders including `CreateContractV2` isolated deploy (verified partial `L-R3-02`: `946e0b47...` -> `CDSJ2VM6...`), `approve_funding`, `set_pause`, `revoke`, and `remove` (fail-closed `503` when RPC/contract unavailable).
  - Top-left workspace wallet picker inside `/app` using `@creit.tech/stellar-wallets-kit@2.8.0` (Varial, formerly Freighter; xBull, Hana, Albedo, LOBSTR, and lazy-loaded Stellar WalletConnect QR when `NEXT_PUBLIC_WALLETCONNECT_PROJECT_ID` is set) and desktop EIP-6963 EVM wallets (MetaMask, Rabby, Coinbase Wallet). Mobile EVM WalletConnect QR remains excluded under narrowed scope exception `SE-R3-01`.
  - Honest indexer finality/gap telemetry, auto-discovery of R3 treasuries, and secret-redacted `orb_dead_letter` logging.
  - Additive R3 OpenAPI 3.1 contract (`docs/developers/openapi-r3.yaml`), `@orbitra/sdk/r3` and `orbitra_sdk::r3`, `44` disk-backed `/docs` routes (including `docs/architecture/` and `docs/hackathon/`), and strict `scripts/verify-evidence-r3.mjs` validator.
- **Runtime Config (`R2.1` baseline):** Bound to `config/testnet.manifest.json` (`revision = R2.1`, `specDigest = e031886a57b05f289cb1cb14c5596d9c3ff36b16d4f267c2b48fc416806cd691`) with `orbitra-api`, `orbitra-web`, `orbitra-indexer`, and PostgreSQL 17 (`orbitra_testnet`).

### Deployed Contracts

| Component | Network | Address |
| :--- | :--- | :--- |
| `TreasuryPolicy` (Soroban) | `stellar:testnet` | [`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`](https://stellar.expert/explorer/testnet/contract/CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ) |
| `RailCctp` (Soroban) | `stellar:testnet` | [`CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T`](https://stellar.expert/explorer/testnet/contract/CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T) |
| `RailLayerzero` (Soroban) | `stellar:testnet` | [`CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR`](https://stellar.expert/explorer/testnet/contract/CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR) |
| `RailAxelar` (Soroban) | `stellar:testnet` | [`CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE`](https://stellar.expert/explorer/testnet/contract/CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE) |
| `ORBLZ` SAC (Soroban) | `stellar:testnet` | [`CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO`](https://stellar.expert/explorer/testnet/contract/CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO) |
| `ORBAX` ITS (Soroban) | `stellar:testnet` | [`CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4`](https://stellar.expert/explorer/testnet/contract/CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4) |
| `OrbitraVault` (EVM) | `eip155:11155111` | [`0x1324eE360C5e0B18fc793DE9712F3266447Da7BA`](https://sepolia.etherscan.io/address/0x1324eE360C5e0B18fc793DE9712F3266447Da7BA) |
| `ReferenceDeposit` (EVM) | `eip155:11155111` | [`0x2A4951dec50691aCe423b828eDeA7bb190838F7d`](https://sepolia.etherscan.io/address/0x2A4951dec50691aCe423b828eDeA7bb190838F7d) |
| `OrbitraTestOFT` (EVM) | `eip155:11155111` | [`0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342`](https://sepolia.etherscan.io/address/0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342) |
| `ORBAX` InterchainToken (EVM) | `eip155:11155111` | [`0xd1b6312217c8ce503be60a067a3b70a663941d8a`](https://sepolia.etherscan.io/address/0xd1b6312217c8ce503be60a067a3b70a663941d8a) |

### Live Verification Evidence (`L01-L08` + L1 Adversarial Proofs)

- **`L01` Policy Upgrade & Multi-Rail Wiring:** WASM `3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f` ([`f3cd5955...`](https://stellar.expert/explorer/testnet/tx/f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2)) and `set_rails` ([`e78ed10b...`](https://stellar.expert/explorer/testnet/tx/e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2))
- **`L02` Sepolia -> Stellar USDC:** Standard burn [`0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e`](https://sepolia.etherscan.io/tx/0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e) -> `mint_and_forward` [`3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc`](https://stellar.expert/explorer/testnet/tx/3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc); Fast burn [`0x880219d93b6e2f02b3ea83417363349d2df709a2ed7c1b25775e951e34105148`](https://sepolia.etherscan.io/tx/0x880219d93b6e2f02b3ea83417363349d2df709a2ed7c1b25775e951e34105148) -> [`4f3db6847737caf30be3cddeea7683cfe9f79cd162590cef6da96a4501d51763`](https://stellar.expert/explorer/testnet/tx/4f3db6847737caf30be3cddeea7683cfe9f79cd162590cef6da96a4501d51763)
- **`L03` Outbound `COMPLETED` (`1.0000000 USDC`):** Dispatch [`fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a`](https://stellar.expert/explorer/testnet/tx/fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a) -> `receiveCctp` [`0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e`](https://sepolia.etherscan.io/tx/0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e) -> `execute` [`0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1`](https://sepolia.etherscan.io/tx/0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1) -> `withdraw` [`0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f`](https://sepolia.etherscan.io/tx/0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f)
- **`L04` Over-Cap Recovery `RECLAIMED` (`2.0000000 USDC`):** Dispatch [`dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7`](https://stellar.expert/explorer/testnet/tx/dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7) -> `receiveCctp` [`0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf`](https://sepolia.etherscan.io/tx/0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf) -> `execute` rejected to `RECOVERABLE` [`0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832`](https://sepolia.etherscan.io/tx/0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832) -> beneficiary `reclaim` [`0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc`](https://sepolia.etherscan.io/tx/0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc)
- **`L06` LayerZero OFT V2 (`0.1000000 ORBLZ` = `1000000` atomic -> `100000` minted):** Dispatch [`8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28`](https://stellar.expert/explorer/testnet/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28) ([LayerZero Scan `DELIVERED`](https://testnet.layerzeroscan.com/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28)) -> Executor `lzReceive` [`0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8`](https://sepolia.etherscan.io/tx/0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8)
- **`L07` Axelar ITS (`1.000000 ORBAX` burned -> `1000000` minted):** Dispatch [`a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8`](https://stellar.expert/explorer/testnet/tx/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8) ([Axelarscan](https://testnet.axelarscan.io/gmp/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8)) -> Sepolia mint [`0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3`](https://sepolia.etherscan.io/tx/0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3)
- **Adversarial L1 `FAILED` Enforcement:** Duplicate `OrbitraVault.receiveCctp` [`0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4`](https://sepolia.etherscan.io/tx/0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4) and non-endpoint `OrbitraTestOFT.lzReceive` [`0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299`](https://sepolia.etherscan.io/tx/0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299) reverted on Sepolia (`status 0x0`)

## Supported Routes (`R2.1`)

| Route ID | Provider | Path | Operation | Recovery Semantics | Testnet Manifest Status |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `cctp-stellar-sepolia-usdc-v1` | Circle CCTP V2 | `stellar:testnet` (domain `27`) -> `eip155:11155111` (domain `0`) | `TRANSFER_AND_ACTION` (`OrbitraVault` + `ReferenceDeposit`) | Beneficiary retry or single `86400s` timelock reclaim on action failure | `LIVE_VERIFIED` (`enabled`) |
| `cctp-sepolia-stellar-usdc-v1` | Circle CCTP V2 | `eip155:11155111` (domain `0`) -> `stellar:testnet` (domain `27`) | `TRANSFER` | None (final upon bridge mint) | `LIVE_VERIFIED` (`enabled`) |
| `oft-stellar-sepolia-orblz-v1` | LayerZero V2 OFT | `stellar:testnet` (EID `40600`) -> `eip155:11155111` (EID `40161`) | `TRANSFER` (lock on Stellar, mint remote OFT) | None | `LIVE_VERIFIED` (`enabled`) |
| `its-stellar-sepolia-orbax-v1` | Axelar ITS | `stellar-2026-q1-2` -> `ethereum-sepolia` | `TRANSFER` | None | `LIVE_VERIFIED` (`enabled`) |

## Repository Layout

- `contracts/stellar/`: Soroban Rust contracts (`treasury-policy` with admin-gated `pin_wasm`/`upgrade`/`rollback`, `rail-cctp`, `rail-layerzero`, `rail-axelar`)
- `contracts/external/`: EVM Solidity contracts (`OrbitraVault`, `ReferenceDeposit`, external OFT/ITS settlement harnesses)
- `crates/`: Rust domain arithmetic (`orbitra-domain`), deterministic settlement reducer (`orbitra-settlement`), canonical wire DTOs (`orbitra-rail-common`), rail clients (`rail-cctp`, `rail-layerzero`, `rail-axelar`), Axum API (`orbitra-api`), indexer (`orbitra-indexer`), SDK (`orbitra-sdk`), and bounded agent runtime (`orbitra-agent`)
- `packages/`: Generated OpenAPI TypeScript schemas (`@orbitra/generated-types`) and `@orbitra/sdk`
- `apps/web/`: Next.js 16 web console, route explorer, interactive demo, and rendered documentation portal
- `migrations/`: PostgreSQL 17 schema and views (`38` forced-RLS tables across `0001..0005`, `security_invoker` views)
- `spec/`: Frozen R2.1 OpenAPI, domain types, transition rules, route matrix, and HTTP/event fixtures
- `docs/`: `44` disk-backed Markdown documentation pages, `docs/developers/openapi-r3.yaml`, `docs/architecture/`, and `docs/hackathon/`
- `scripts/`: Toolchain checks, schema validation, R2.1 and R3 evidence validators (`verify-evidence.mjs`, `verify-evidence-r3.mjs`), bidirectional coverage audits, worker verification, and testnet harnesses (`scripts/testnet/`)

## Prerequisites

- Rust `1.100.1` with target `wasm32v1-none`
- Node `v22.22.0` and `pnpm` `10.32.1`
- Python `3.14` (with `pip` dependencies from `scripts/requirements.txt`)
- Foundry `1.5.1` (`forge`) and `solc` `0.8.30` (on Windows, executed via WSL Ubuntu; installed cleanly with `bash scripts/install-contract-tools.sh` on Linux/macOS)
- PostgreSQL `17.10+` (`initdb`, `pg_ctl`, `psql`, `pg_dump`, `pg_restore`) or Docker daemon
- `jq` and `gitleaks`

## Quickstart (Clean Clone Verification)

Run all commands from the repository root in this exact order:

```bash
# 1. Install pinned Node/Python/Cargo dependencies (on Linux/macOS)
bash scripts/bootstrap.sh
# Windows PowerShell/Git Bash with preinstalled Node 22.22.0 / Python 3.14:
#   pnpm install --frozen-lockfile && cargo fetch --locked

# 2. Verify pinned runtimes, 15 Rust workspace members, and spec integrity
bash scripts/doctor.sh

# 3. Verify 1:1 parity across spec/, TypeScript generated types, and Rust wire DTOs
bash scripts/check-schema.sh

# 4. Run full local verification suite across all 8 tracks + Playwright E2E
ORBITRA_RUN_PLAYWRIGHT=1 bash scripts/verify-worker.sh ALL

# 5. Run PostgreSQL 17 RLS & restore verification + testnet release check
bash scripts/test-db.sh
ORBITRA_MODE=TESTNET bash scripts/release-check.sh

# 6. Build release Soroban WASM targets
cargo build --release --target wasm32v1-none --locked --offline \
  -p orbitra-treasury-policy \
  -p orbitra-soroban-cctp \
  -p orbitra-soroban-layerzero \
  -p orbitra-soroban-axelar

# 7. Verify bidirectional coverage, risk classifier, provenance, and secret scans
bash scripts/audit-coverage.sh
bash scripts/audit-coverage.sh --self-test
bash scripts/test-classifier.sh
bash scripts/provenance.sh
node --test tests/e08/verify-evidence-r3.test.mjs
bash scripts/scan-secrets.sh
```

## Local Web & API Run (`ORBITRA_MODE=LOCAL`)

```bash
# Build and start the web application on port 3000
pnpm --filter @orbitra/web build
pnpm --filter @orbitra/web start

# Or launch the full stack with Docker Compose
docker compose --profile foundation up --build
```

## Testnet Harness and Known Limitations

`ORBITRA_MODE=LOCAL` runs against frozen fixtures and loopback HTTP mocks by default for deterministic offline verification. Live `ORBITRA_MODE=TESTNET` binds against `config/testnet.manifest.json`, real RPC endpoints, deployed Soroban/Sepolia contracts across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS, PostgreSQL 17, and `orbitra-indexer` (`scripts/testnet/README.md`).

For current prototype boundaries, recovery rules, and verified live proofs (`L01-L08`), read [docs/LIMITATIONS.md](docs/LIMITATIONS.md) and [docs/TESTING.md](docs/TESTING.md).

## License

Licensed under [LICENSE](LICENSE). See [NOTICE](NOTICE) for third-party and dependency notices.
