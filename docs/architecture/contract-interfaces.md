# Contract Interfaces

> **Environment and status:** Testnet-only (`stellar:testnet` and Sepolia `eip155:11155111`). Unaudited. Test assets only (`USDC` testnet, `ORBLZ`, `ORBAX`). Contract IDs below are historical R2.1 `L01..L08` testnet deployments from [testnet.r2.1.manifest.json](../../config/testnet.r2.1.manifest.json). Local R3 source updates (such as `UsedDigest(BytesN<32>)` on Stellar rail contracts) are not yet deployed to those addresses.

## Deployed R2.1 Testnet Contracts (Orbitra)

Manifest revision `R2.1`, epoch `0x1111111111111111111111111111111111111111111111111111111111111111`, spec digest `e031886a57b05f289cb1cb14c5596d9c3ff36b16d4f267c2b48fc416806cd691`:

### Stellar Testnet (`stellar:testnet`)

| Contract | Address | Notes |
| --- | --- | --- |
| `treasuryPolicy` | `CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ` | Soroban policy contract (`contracts/stellar/treasury-policy`) |
| `railCctp` | `CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T` | Binds a single `treasury` in `__constructor`; R2.1 runs prior bytecode |
| `railLayerzero` | `CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR` | Binds a single `treasury` in `__constructor`; R2.1 runs prior bytecode |
| `railAxelar` | `CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE` | Binds a single `treasury` in `__constructor`; R2.1 runs prior bytecode |
| `orblzSac` | `CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO` | Test asset `ORBLZ` SAC (7 decimals) |
| `orbaxIts` | `CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4` | Test asset `ORBAX` ITS (6 decimals) |

### Sepolia Testnet (`eip155:11155111`)

| Contract | Address | Notes |
| --- | --- | --- |
| `orbitraVault` | `0x1324eE360C5e0B18fc793DE9712F3266447Da7BA` | Destination vault |
| `referenceDeposit` | `0x2A4951dec50691aCe423b828eDeA7bb190838F7d` | Escrow with real `86,400s` recovery timelock (`cctp-stellar-sepolia-usdc-v1` only) |
| `orbitraTestOft` | `0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342` | Test asset `ORBLZ` OFT (6 decimals); local source adds `processedNonces[srcEid][sender][nonce]` |
| `orbaxInterchainAsset` | `0xd1b6312217c8ce503be60a067a3b70a663941d8a` | Test asset `ORBAX` interchain asset (6 decimals) |

> **Per-treasury isolation (pending R3):** Because `rail-cctp`, `rail-layerzero`, and `rail-axelar` bind a single `treasury` address in `__constructor`, `ADR-R3-02` (proposed) isolates each treasury by deploying a dedicated `TreasuryPolicy` plus bound rail instance set under a new R3 manifest epoch, keeping the R2.1 `L01..L08` deployments intact.

## External Protocol Addresses

From [route-matrix.yaml](../../spec/route-matrix.yaml) and verified official primary sources:

| Protocol | Network / ID | Role | Address / Asset ID |
| --- | --- | --- | --- |
| Circle CCTP V2 | Stellar Testnet (domain `27`) | `messenger` | `CDNG7HXAPBWICI2E3AUBP3YZWZELJLYSB6F5CC7WLDTLTHVM74SLRTHP` |
| Circle CCTP V2 | Stellar Testnet (domain `27`) | `transmitter` | `CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY` |
| Circle CCTP V2 | Stellar Testnet (domain `27`) | `forwarder` | `CA66Q2WFBND6V4UEB7RD4SAXSVIWMD6RA4X3U32ELVFGXV5PJK4T4VSZ` |
| Circle CCTP V2 | Stellar Testnet | Testnet `USDC` (7 dec) | `stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5` |
| Circle CCTP V2 | Sepolia (domain `0`) | `messenger` | `0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA` |
| Circle CCTP V2 | Sepolia (domain `0`) | `transmitter` | `0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275` |
| Circle CCTP V2 | Sepolia | Testnet `USDC` (6 dec) | `eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238` |
| LayerZero V2 | Stellar Testnet (EID `40600`) | `endpoint` | `CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV` |
| LayerZero V2 | Stellar Testnet (EID `40600`) | `sendLibrary` / `receiveLibrary` | `CCMLPCAWCPIIMXOHJJKU3NZLOFTT2O6QTB2UUFPN6SEHLK35QRHVKKMB` |
| LayerZero V2 | Stellar Testnet (EID `40600`) | `executor` | `CCAVZ7ESAV3PDJ6PISRCXVZCXFFH4NGI7K7MVMZZDR33LC5AD3UPZATT` |
| LayerZero V2 | Sepolia (EID `40161`) | `endpoint` | `0x6edce65403992e310a62460808c4b910d972f10f` |
| LayerZero V2 | Sepolia (EID `40161`) | `sendLibrary` | `0xcc1ae8cf5d3904cef3360a9532b477529b177cce` |
| LayerZero V2 | Sepolia (EID `40161`) | `receiveLibrary` | `0xdaf00f5ee2158dd58e0d3857851c432e34a3a851` |
| LayerZero V2 | Sepolia (EID `40161`) | `executor` | `0x718b92b5cb0a5552039b593faf724d182a881eda` |
| Axelar ITS | Stellar Testnet (`stellar-2026-q1-2`) | `its` | `CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP` |
| Axelar ITS | Stellar Testnet (`stellar-2026-q1-2`) | `gateway` | `CB2JYOOZPHO43R57TC5PXV22QICKIDC5NKRF62BZG2J6JYFUIQPIAYY3` |
| Axelar ITS | Stellar Testnet (`stellar-2026-q1-2`) | `gas` | `CCLZOCGHHC6F6JCZHEUP53LDQHRBPPCNRYXOVFZFS3O63OGRC47CKCGV` |
| Axelar ITS | Stellar Testnet (`stellar-2026-q1-2`) | `xlm` | `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC` |
| Axelar ITS | Sepolia (`ethereum-sepolia`) | `its` | `0xB5FB4BE02232B1bBA4dC8f81dc24C26980dE9e3C` |
| Axelar ITS | Sepolia (`ethereum-sepolia`) | `gateway` | `0xe432150cce91c13a887f7D836923d5597adD8E31` |
| Axelar ITS | Sepolia (`ethereum-sepolia`) | `gas` | `0xbE406F0189A0B4cf3A05C286473D23791Dd44Cc6` |

## `TreasuryPolicy` Public Interface (Soroban)

Source: [lib.rs](../../contracts/stellar/treasury-policy/src/lib.rs) (22 public functions: `__constructor` + 21 contract methods).

| Function | Signature (excluding `env: Env`) | Auth / Key Behavior in `lib.rs` |
| --- | --- | --- |
| `__constructor` | `(admins: Vec<Address>, operators: Vec<Address>, epoch: BytesN<32>, rails: Vec<Address>) -> Result<(), ContractError>` | Requires auth from `admins[0]`; validates unique non-empty sets within `MAX_ADMINS`/`MAX_OPERATORS`/`MAX_RAILS` and enforces pairwise disjoint sets; sets version `0`, `paused = false` |
| `activate` | `(admin: Address, version: u32, rules: Rules) -> Result<(), ContractError>` | Admin auth; strictly increments `current_version + 1`; validates rules against admins; stores policy and `compute_policy_digest` hash |
| `set_pause` | `(admin: Address, paused: bool) -> Result<(), ContractError>` | Delegates to `dispatch::exec_set_pause` |
| `revoke` | `(admin: Address, version: u32) -> Result<(), ContractError>` | Delegates to `dispatch::exec_revoke` |
| `delegate` | `(admin: Address, grant: Grant) -> Result<(), ContractError>` | Admin auth; fails if paused; rejects zero/duplicate `id`, admin/operator/self as `agent`, unsupported route (`ROUTE_CCTP_OUT`, `ROUTE_OFT_OUT`, `ROUTE_ITS_OUT`), invalid asset length, non-positive/over-max `cap`, or expired `until` |
| `remove` | `(admin: Address, grant_id: BytesN<32>) -> Result<(), ContractError>` | Delegates to `dispatch::exec_remove` |
| `pin_wasm` | `(admin: Address, current_wasm_hash: BytesN<32>) -> Result<(), ContractError>` | Delegates to `dispatch::exec_pin_wasm` |
| `upgrade` | `(admin: Address, new_wasm_hash: BytesN<32>) -> Result<(), ContractError>` | Delegates to `dispatch::exec_upgrade` |
| `rollback` | `(admin: Address) -> Result<(), ContractError>` | Delegates to `dispatch::exec_rollback` |
| `approve` | `(admin: Address, intent: BoundIntent, until: u64) -> Result<(), ContractError>` | Admin auth (`admin` must also be in `rules.approvers`); fails if paused, `admin == intent.proposer`, `until != intent.deadline`, wrong/revoked version, bad `policy_hash`, replay (`nonce`, `outcome`, `funding_used`, prior approval), or outside window |
| `approve_funding` | `(admin: Address, digest: BytesN<32>, until: u64) -> Result<(), ContractError>` | Admin auth; fails if paused, zero digest, expired `until`, or replay; marks `funding_used = true` to block reuse |
| `reserve` | `(operator: Address, intent: BoundIntent) -> Result<(), ContractError>` | Operator auth; fails if paused, version/hash mismatch, replay, expired or `deadline > next_midnight`, fewer than `rules.threshold` valid non-proposer approvals, or `per_intent` / `daily` / `exposure` cap exceeded; stores hold and sets `OUTCOME_HELD` |
| `dispatch` | `(operator: Address, intent: BoundIntent) -> Result<(), ContractError>` | Delegates to `dispatch::exec_dispatch` |
| `void` | `(admin: Address, digest: BytesN<32>) -> Result<(), ContractError>` | Admin auth; if `OUTCOME_HELD`, removes hold, decrements `held`, extends nonce TTL, sets `OUTCOME_VOID`; if `OUTCOME_ABSENT` with any admin approval, sets `OUTCOME_VOID` |
| `expire` | `(digest: BytesN<32>) -> Result<(), ContractError>` | Permissionless once `status == OUTCOME_HELD` and `now > hold.deadline`; removes hold, decrements `held`, extends nonce TTL, sets `OUTCOME_VOID` |
| `policy` | `(version: u32) -> Result<Rules, ContractError>` | Read-only lookup for stored `Rules` |
| `outcome` | `(digest: BytesN<32>) -> Result<u32, ContractError>` | Read-only lookup for intent outcome code |
| `budget` | `(asset: Bytes, day: u64) -> Result<(i128, i128, i128), ContractError>` | Read-only tuple `(used, held, lifetime)` |
| `active_wasm` | `() -> Option<BytesN<32>>` | Read-only active WASM hash |
| `prev_wasm` | `() -> Option<BytesN<32>>` | Read-only previous WASM hash for rollback |
| `set_rails` | `(admin: Address, rails: Vec<Address>) -> Result<(), ContractError>` | Delegates to `dispatch::exec_set_rails` |
| `rails` | `() -> Vec<Address>` | Read-only configured rail contract addresses |

### Referenced Fields and Error Variants

Fields directly referenced in [lib.rs](../../contracts/stellar/treasury-policy/src/lib.rs) (full struct definitions live in `storage.rs`):
- `Rules`: `approvers`, `start`, `end`, `threshold`, `per_intent`, `daily`, `exposure`
- `Grant`: `id`, `agent`, `route`, `asset`, `cap`, `until`
- `BoundIntent`: `proposer`, `deadline`, `version`, `policy_hash`, `nonce`, `source_asset`, `gross`
- `ContractError` variants referenced: `Auth`, `Route`, `Version`, `Paused`, `State`, `Replay`, `Amount`, `Expired`, `Evidence`, `Approval`, `Budget`

### Outcome Transitions Visible in `lib.rs`

```mermaid
flowchart LR
  ABS["OUTCOME_ABSENT"] -->|"reserve (valid approvals >= threshold & budget ok)"| HELD["OUTCOME_HELD"]
  ABS -->|"void (admin auth, has any approval)"| VOID["OUTCOME_VOID"]
  HELD -->|"void (admin auth)"| VOID
  HELD -->|"expire (permissionless, now > hold.deadline)"| VOID
  HELD -->|"dispatch (implemented in dispatch.rs)"| DISP["Dispatched to rail"]
```

## Rail and Destination Contract Notes

- **Stellar rail adapters (`rail-cctp`, `rail-layerzero`, `rail-axelar`):** Constructors bind a single `treasury` address. Local source adds `UsedDigest(BytesN<32>)` with TTL extension; live R2.1 testnet addresses still run prior bytecode.
- **`OrbitraTestOFT.sol` (`contracts/external/rail-layerzero/OrbitraTestOFT.sol`):** Includes `processedNonces[srcEid][sender][nonce]` replay map.
- **`ReferenceDeposit` (`0x2A4951dec50691aCe423b828eDeA7bb190838F7d`):** Enforces the real `86,400s` recovery timelock for `cctp-stellar-sepolia-usdc-v1` only.
- **Test assets:** `ORBLZ` (Stellar SAC `7` dec / Sepolia OFT `6` dec) and `ORBAX` (Stellar ITS `6` dec / Sepolia interchain asset `6` dec) are testnet-only assets with no real value.

## Related Documents

- [system.md](./system.md)
- [trust-boundaries.md](./trust-boundaries.md)
- [settlement-sequences.md](./settlement-sequences.md)
- [decisions.md](./decisions.md)
