# ADR-F1: Per-Treasury Rail and Cross-Chain Endpoint Isolation for Tallyrail R3

- **Status:** Proposed (R3 Closure-2 Architecture Gate)
- **Scope:** Soroban contracts (`treasury-policy`, `rail-cctp`, `rail-layerzero`, `rail-axelar`), Sepolia contracts (`OrbitraVault.sol`, `OrbitraTestOFT.sol`), Rust API (`crates/api/src/rails.rs`, `crates/api/src/treasury.rs`), deployment tooling (`scripts/testnet/deploy-r3-treasury.sh`), and R3 manifest template (`config/testnet.r3.manifest.example.json`).
- **Immutability Invariant:** `evidence/lead/` and `config/testnet.r2.1.manifest.json` (R2.1 baseline) are frozen provenance artifacts and MUST NOT be modified or overwritten.

---

## 1. Context

Tallyrail's frozen R2.1 testnet baseline is recorded in `config/testnet.r2.1.manifest.json`:
- `contracts.stellar.treasuryPolicy`: `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`
- `contracts.stellar.railCctp`: `CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T`
- `contracts.stellar.railLayerzero`: `CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR`
- `contracts.stellar.railAxelar`: `CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE`
- `contracts.stellar.orblzSac`: `CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO`
- `contracts.stellar.orbaxIts`: `CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4`
- `contracts.sepolia.orbitraVault`: `0x1324eE360C5e0B18fc793DE9712F3266447Da7BA`
- `contracts.sepolia.referenceDeposit`: `0x2A4951dec50691aCe423b828eDeA7bb190838F7d`
- `contracts.sepolia.orbitraTestOft`: `0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342`
- `contracts.sepolia.orbaxInterchainAsset`: `0xd1b6312217c8ce503be60a067a3b70a663941d8a`

For R3 Closure-2, Tallyrail must support at least two isolated live R3 treasuries (`T1` and `T2`) with distinct epochs, distinct `admins`, and distinct `operators`, without mutating R2.1 (`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ`) or `evidence/lead/`.

Two parts of the R3 stack previously assumed a shared singleton rail topology:
1. `crates/api/src/treasury.rs:2040`: TESTNET `CreateTreasury` passed global `backend.config.rails.r3_policy_wasm_hash` and `backend.config.rails.r3_default_rails` into `try_prepare_create_treasury_xdr` (`CreateContractV2`), alongside global `ApiRailConfig` fields (`vault_evm`, `lz_oft_contract`, `lz_sepolia_oft`).
2. `scripts/testnet/deploy-r3-treasury.sh`: previously uploaded/deployed only `treasury_policy.wasm` with a single `ORBITRA_R3_RAILS_JSON` list and had no per-treasury rail deployment, precomputation, or isolation guardrails.

Deploying `T1` and `T2` against shared `r3_default_rails` or a single `orbitraVault` / `orbitraTestOft` is invalid on-chain across all five rail/settlement contracts.

---

## 2. Exact Root-Cause Analysis: Why Current Contracts Impose 1:1 Bindings

| Component | Observed Constructor / Storage Binding | Mutability | Why Sharing Across `T1` and `T2` Fails |
|---|---|---|---|
| `contracts/stellar/treasury-policy/src/lib.rs` | `__constructor(admins: Vec<Address>, operators: Vec<Address>, epoch: BytesN<32>, rails: Vec<Address>)` | Constructor-bound per instance | Each treasury instance owns one `epoch`, one admin/operator set, and one allowlisted `rails` list. |
| `contracts/stellar/rail-cctp/src/lib.rs` | `__constructor(env, treasury: Address, provider: Address, token: Address, config: Bytes)` (`DataKey::Treasury`, `DataKey::Config`) | Constructor-bound singletons | `burn(env, treasury, intent)` requires `treasury == stored_treasury`, `intent.treasury == stored_treasury`, `treasury.require_auth()`, and `intent.epoch == cfg.epoch`. |
| `contracts/stellar/rail-layerzero/src/lib.rs` | `OftRailContract::__constructor(env, treasury: Address, endpoint: Address, xlm_sac: Address, sac_token: Address, remote_peer_b32: BytesN<32>, epoch: BytesN<32>)` (`DataKey::Config`, `DataKey::XlmSac`, `DataKey::EpochBytes`) | Constructor-bound singletons | Enforces `treasury == config.treasury`, `intent.treasury == config.treasury`, `intent.epoch == epoch_bytes`, and routes to single `remote_peer_b32`. |
| `contracts/external/rail-layerzero/OrbitraTestOFT.sol` | `bytes32 public peerStellar;` via `setPeer(bytes32 _peerStellar)` | Write-once (`if (peerStellar != bytes32(0)) revert PeerAlreadySet();`) | Holds one Stellar peer slot (`peerStellar`). Cannot register a second Soroban `rail-layerzero` adapter. |
| `contracts/stellar/rail-axelar/src/lib.rs` | `__constructor(env, treasury: Address, provider: Address, token: Address, config: Bytes)` (`DataKey::Treasury`, `DataKey::Token`, `DataKey::Config`) | Constructor-bound singletons | Enforces `stored_treasury`, `cfg.epoch`, and `cfg.token_id`. Rejects calls from any other treasury or epoch. |
| `contracts/external/settlement/OrbitraVault.sol` | `constructor(transmitter_, token_, sourceMessenger_, sourceTreasury_, sourceToken_, referenceDeposit_)` | EVM `immutable` (`sourceTreasury`, etc.) | Pins one `sourceTreasury` (and single `sourceMessenger` / `referenceDeposit`) at EVM deployment. |

### Exact On-Chain Failure Trace When Sharing Rails Across `T1` and `T2`

1. **Sharing R2.1 `r3_default_rails` (`CBZVATUB...`, `CAERXR7A...`, `CBLEARTJ...`):**
   - `T1` or `T2` passes `TreasuryPolicy`, then calls the R2.1 rail adapter.
   - The adapter compares `treasury == stored_treasury` against `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ` and `intent.epoch == cfg.epoch`, failing with `Error::Auth` / `Error::State`.
2. **Pointing `T2` at `T1`'s rail adapters or Sepolia contracts:**
   - Calling `R_cctp(T1).burn(T2, intent)` fails `T2 == T1` (`Error::Auth`), `T1.require_auth()`, and `epoch_2 == epoch_1` (`Error::State`).
   - Calling `OrbitraTestOFT(T1).setPeer(bytes32(R_lz(T2)))` reverts with `PeerAlreadySet()`.
   - `OrbitraVault(T1)` rejects settlements whose `sourceTreasury` differs from its immutable `sourceTreasury`.

**Conclusion:** Rail adapters and EVM endpoints MUST NOT be shared across `T1`, `T2`, or R2.1.

---

## 3. Cleanest Honest Topologies (`T1`, `T2`)

Without altering existing Soroban or Solidity contract ABIs:

### Option A (Primary): Full 1:1 Isolated Stack for Both `T1` and `T2`
- **R2.1 (`config/testnet.r2.1.manifest.json`, `evidence/lead/`):** Frozen, never mutated.
- **R3 Treasury `T1`:** Dedicated `TreasuryPolicy(T1)` + `rail-cctp(T1)` + `rail-layerzero(T1)` + `rail-axelar(T1)` + `OrbitraVault(T1)` + `OrbitraTestOFT(T1)`.
- **R3 Treasury `T2`:** Dedicated `TreasuryPolicy(T2)` (`epoch_2 != epoch_1`, distinct `admins_2`, `operators_2`) + `rail-cctp(T2)` + `rail-layerzero(T2)` + `rail-axelar(T2)` + `OrbitraVault(T2)` + `OrbitraTestOFT(T2)`.

### Option B (Minimal Fallback): Asymmetric Capability-Gated Isolation
- **`T1`:** Full 3-rail isolated stack.
- **`T2`:** Isolated `TreasuryPolicy(T2)` + only the isolated Soroban rail(s) backed by dedicated Sepolia contracts for `T2` (e.g., `rail-cctp(T2)` + `OrbitraVault(T2)`). Unprovisioned rails are omitted from `TreasuryPolicy(T2)` allowlisted `rails`, marked `enabled: false, contract_id: null` in `config/testnet.r3.manifest.json`, and rejected by the backend instead of aliasing `T1` or R2.1.

---

## 4. Breaking the Constructor Dependency Cycle Without Changing Contracts

Soroban `CreateContractV2` derives contract IDs deterministically from `(network_passphrase, deployer_address, salt)` before any contract initialization runs:

1. **Phase 1 (Offline/Read-Only ID Precomputation):** Choose unique 32-byte salts for `T_i` and its rail adapters; run `scripts/testnet/deploy-r3-treasury.sh --precompute-only` (computes deterministic `C...` IDs cleanly via `stellar contract id`).
2. **Phase 2 (Sepolia Deployment):** Deploy `OrbitraVault(T_i)` with `sourceTreasury_ = bytes32(T_i)` and `OrbitraTestOFT(T_i)`, invoking `setPeer(bytes32(R_lz_i))`.
3. **Phase 3 (Soroban Rail + Policy Deployment):** Upload WASMs once (`treasury_policy`, `rail_cctp`, `rail_layerzero`, `rail_axelar`), deploy each enabled rail adapter bound to `PREDICTED_POLICY_ID` and `epoch_i`, then deploy `TreasuryPolicy(T_i)` with the isolated rails list and assert the deployed address matches `PREDICTED_POLICY_ID`.

---

## 5. Backend & Tooling Alignment

- `ApiRailConfig` (`crates/api/src/rails.rs`) currently carries global `vault_evm`, `lz_oft_contract`, `lz_sepolia_oft`, `r3_policy_wasm_hash`, and `r3_default_rails` for single-treasury TESTNET operation (`crates/api/src/treasury.rs:2040`).
- Multi-treasury R3 deployment must isolate per-treasury bindings by `treasury_policy` in `config/testnet.r3.manifest.json` (modeled in `config/testnet.r3.manifest.example.json`) and validate disjointness from `config/testnet.r2.1.manifest.json` (R2.1) and sibling treasuries.
- `scripts/testnet/deploy-r3-treasury.sh` enforces dry-run by default, requires `--execute` for chain/manifest writes, validates pairwise disjointness against all IDs in `config/testnet.manifest.json` and sibling entries in `config/testnet.r3.manifest.json`, refuses edits to `evidence/lead/` or `config/testnet.manifest.json`, and uses exact `OftRailContract::__constructor` arguments (`--treasury`, `--endpoint`, `--xlm_sac`, `--sac_token`, `--remote_peer_b32`, `--epoch`).
