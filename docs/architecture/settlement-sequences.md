# Settlement Sequences

> **Environment and status:** Testnet-only (`stellar:testnet` and Sepolia `eip155:11155111`). Unaudited. Test assets only (`USDC` testnet, `ORBLZ`, `ORBAX`). Diagrams reflect the canonical protocol flows in [route-matrix.yaml](../../spec/route-matrix.yaml), [lib.rs](../../contracts/stellar/treasury-policy/src/lib.rs), and [0001_foundation.sql](../../migrations/0001_foundation.sql). SEP-10/SIWE HTTP verification, multi-wallet adapters, and per-treasury isolated R3 deployments remain pending.

All 4 directed routes use `EXACT_IN` quoting (`quoteSeconds: 120`), 30-minute delay thresholds (`delayMinutes: 30`), pre-dispatch `void` only, and no automatic cross-rail fallback.

## 1. CCTP V2 Outbound (`TRANSFER_AND_ACTION`)

Route: `cctp-stellar-sepolia-usdc-v1` (Stellar domain `27` -> Sepolia domain `0`, `USDC` `7` -> `6` decimals, reject dust, min `10` / max `20,000,000` atomic, fees: USDC withheld, XLM source, ETH destination).

```mermaid
sequenceDiagram
  autonumber
  actor Proposer as Proposer / Agent
  actor Admin as Treasury Admin
  actor Operator as Finance Operator
  participant Policy as TreasuryPolicy (Stellar)
  participant Rail as rail-cctp (Stellar)
  participant Iris as Circle Iris Sandbox
  participant Sep as CCTP Transmitter & ReferenceDeposit (Sepolia)
  participant Idx as Indexer (crates/indexer)

  Proposer->>Policy: Submit BoundIntent (valid policy_hash, deadline, nonce, 6-decimal-clean amount)
  Admin->>Policy: approve(admin, intent, until)
  Note over Policy: Checks admin != proposer, active version, threshold
  Operator->>Policy: reserve(operator, intent)
  Note over Policy: Checks approvals >= threshold, per_intent / daily / exposure caps, OUTCOME_HELD
  Operator->>Policy: dispatch(operator, intent)
  Policy->>Rail: Dispatch outbound CCTP burn (domain 27 -> 0)
  Idx->>Policy: Observe closed Stellar ledger & burn tx
  Idx->>Iris: Poll Circle Standard attestation (>= 2000)
  Iris-->>Idx: Signed attestation & message
  Operator->>Sep: Submit mint / ReferenceDeposit action (ETH gas)
  Sep-->>Idx: Emit transmitter receipt, USDC delta & Funded
  Note over Sep: Outcome: Applied and Deposited
  Idx->>Idx: Verify source + dest RPC + Iris, post balanced ledger entries
```

## 2. CCTP Reference Deposit Failure & 86,400s Recovery

The indexer creates the claim from the vault's finalized `Rejected` event. For a claim that becomes eligible by the 86,400s timeout alone, which emits no event, it reads `claims(digest)` at the finalized block.

Recovery applies **only** to `ReferenceDeposit` escrow on `cctp-stellar-sepolia-usdc-v1` (`recovery: true`). Bridge burn and mint are not reversed. The other 3 routes have `recovery: false`.

```mermaid
sequenceDiagram
  autonumber
  participant Sep as ReferenceDeposit (Sepolia)
  participant Idx as Indexer (crates/indexer)
  actor Beneficiary as Beneficiary / Operator
  participant DB as PostgreSQL (orb_recovery_claim)

  Sep-->>Idx: Mint succeeded, Funds escrowed (state FUNDED)
  Note over Sep: Downstream application action fails
  Sep-->>Idx: Finalized Rejected event
  Idx->>DB: Mark intent ACTION_FAILED -> RECOVERABLE, claim state RECOVERABLE (remaining = funded)
  Note over Sep: A rejected claim is RECOVERABLE at once, with no timelock
  Beneficiary->>Sep: Execute reclaim
  Sep-->>Idx: Confirm transfer to beneficiary & Reclaimed event
  Idx->>DB: Mark claim state RECLAIMED (remaining = 0), intent RECLAIMED
  Note over Idx: Verify independent Sepolia RPC balance delta before closing
```

## 3. CCTP V2 Inbound (`TRANSFER`)

Route: `cctp-sepolia-stellar-usdc-v1` (Sepolia domain `0` -> Stellar domain `27`, `USDC` `6` -> `7` decimals, reject dust, min `1` / max `3,000,000` atomic, assisted EOA funding, `recovery: false`, fees: USDC withheld, ETH source, XLM destination).

```mermaid
sequenceDiagram
  autonumber
  actor Admin as Treasury Admin
  actor Funder as Assisted EOA Funder
  participant Policy as TreasuryPolicy (Stellar)
  participant SepCCTP as Sepolia CCTP Messenger (d0)
  participant Iris as Circle Iris Sandbox
  participant Fwd as CctpForwarder (Stellar d27)
  participant Idx as Indexer (crates/indexer)

  Admin->>Policy: approve_funding(admin, digest, until)
  Note over Policy: Marks funding_used = true (blocks reuse for outbound)
  Funder->>SepCCTP: Burn Sepolia USDC (recipient: C treasury via forwarder)
  Idx->>SepCCTP: Verify canonical finalized Sepolia block
  Idx->>Iris: Poll Circle Standard attestation (>= 2000)
  Iris-->>Idx: Signed attestation
  Funder->>Fwd: Execute mint_and_forward (XLM destination fee)
  Fwd-->>Idx: Emit nonce, mint_and_forward & SAC USDC delta
  Idx->>Idx: Match final credit & post balanced ledger entries
```

## 4. LayerZero OFT V2 Outbound (`TRANSFER`)

Route: `oft-stellar-sepolia-orblz-v1` (EID `40600` -> `40161`, `ORBLZ` `7` -> `6` decimals, reject dust, min `10` / max `10,000,000` atomic, `recovery: false`, fees: XLM transaction and `quote_send`).

```mermaid
sequenceDiagram
  autonumber
  actor Admin as Treasury Admin
  actor Operator as Finance Operator
  participant Policy as TreasuryPolicy (Stellar)
  participant LZRail as rail-layerzero (EID 40600)
  participant LZNet as DVNs & Executor
  participant OFT as OrbitraTestOFT (EID 40161)
  participant Scan as LayerZero Scan Testnet
  participant Idx as Indexer (crates/indexer)

  Admin->>Policy: approve(admin, intent, until)
  Operator->>Policy: reserve(operator, intent)
  Operator->>Policy: dispatch(operator, intent)
  Policy->>LZRail: Quote & send OFT (XLM quote_send fee)
  LZRail->>LZNet: Emit packet (GUID) on closed Stellar ledger
  LZNet->>OFT: Deliver packet (processedNonces replay check in local source)
  OFT-->>Idx: Emit PacketDelivered & OFTReceived delta on finalized Sepolia block
  Idx->>Scan: Cross-check delivery status via LayerZero Scan
  Idx->>Idx: Reconcile GUID + destination RPC + Scan, post ledger entries
```

## 5. Axelar ITS Outbound (`TRANSFER`)

Route: `its-stellar-sepolia-orbax-v1` (`stellar-2026-q1-2` -> `ethereum-sepolia`, `ORBAX` `6` -> `6` decimals, exact, min `1` / max `1,000,000` atomic, `recovery: false`, fees: XLM transaction and `GasToken`). Hub mode only on Stellar.

```mermaid
sequenceDiagram
  autonumber
  actor Admin as Treasury Admin
  actor Operator as Finance Operator
  participant Policy as TreasuryPolicy (Stellar)
  participant AxRail as rail-axelar (stellar-2026-q1-2)
  participant AxNet as Axelar Amplifier & ITS Hub
  participant ITS as Sepolia ITS & ORBAX Asset
  participant AxScan as Axelarscan Testnet
  participant Idx as Indexer (crates/indexer)

  Admin->>Policy: approve(admin, intent, until)
  Operator->>Policy: reserve(operator, intent)
  Operator->>Policy: dispatch(operator, intent)
  Policy->>AxRail: Send interchain transfer (XLM + GasToken fees)
  AxRail->>AxNet: Emit gateway/ITS call on closed Stellar ledger
  AxNet->>ITS: Verify via Amplifier & ITS Hub, execute transfer
  ITS-->>Idx: Emit command ID, token ID, ITS execution & ORBAX delta
  Idx->>AxScan: Cross-check status via Axelarscan Testnet
  Idx->>Idx: Match final credit & post ledger entries
```

## Intent State Machine (`orb_intent.status`)

Exact 23 states enforced by the `CHECK` constraint on `orb_intent` in [0001_foundation.sql](../../migrations/0001_foundation.sql):

```mermaid
flowchart LR
  subgraph auth["Proposal & Auth"]
    DRAFT["DRAFT"] --> DENIED["DENIED"]
    DRAFT --> AWAIT["AWAITING_APPROVAL"]
    AWAIT --> AUTH["AUTHORIZED"]
    AWAIT --> CANCEL["CANCELLED"]
    AWAIT --> EXPIRED["EXPIRED"]
    AUTH --> RES["RESERVED"]
    RES --> CANCEL
    RES --> EXPIRED
  end

  subgraph src["Source Submission"]
    RES --> PREP["PREPARED"]
    PREP --> SUBUNK["SUBMISSION_UNKNOWN"]
    PREP --> SUB["SUBMITTED"]
    SUBUNK --> SUB
    SUBUNK --> FSRC["FAILED_SOURCE"]
    PREP --> FSRC
    SUB --> FSRC
    SUB --> FIN["FINALIZED"]
  end

  subgraph transit["Cross-Chain Delivery"]
    FIN --> PEND["PENDING"]
    PEND --> DELAY["DELAYED"]
    DELAY --> DELIV["DELIVERED"]
    PEND --> DELIV
    DELIV --> RECV["RECEIVED"]
  end

  subgraph dst["Destination Action & Recovery"]
    RECV --> COMP["COMPLETED"]
    RECV --> APEND["ACTION_PENDING"]
    APEND --> COMP
    APEND --> AFAIL["ACTION_FAILED"]
    AFAIL --> RECOV["RECOVERABLE"]
    RECOV --> RETRY["RETRY_PENDING"]
    RETRY --> APEND
    RECOV --> RECL["RECLAIMED"]
  end

  RECON["RECONCILIATION_REQUIRED"]
  SUBUNK -.-> RECON
  DELAY -.-> RECON
  AFAIL -.-> RECON
```

## Key Operational Rules

| Rule | Specification |
| --- | --- |
| Quote expiry | `120` seconds on all 4 routes; `orb_quote` enforces `gross > fee_cap`, `fee <= fee_cap`, and `minimum > 0` |
| Pre-dispatch cancellation | `void` only while un-dispatched (`OUTCOME_HELD`, or `OUTCOME_ABSENT` with at least one approval); `expire` releases holds after `now > deadline` |
| Post-dispatch retry | Operator same-message remediation only; no automatic fallback to another rail |
| Delay threshold | `30` minutes (`delayMinutes: 30`) |
| Finality | Stellar closed ledger; Sepolia canonical finalized block; Circle Standard `>= 2000` for CCTP V2 |
| Dust handling | `USDC` (7/6) and `ORBLZ` (7/6) reject seventh-digit dust; `ORBAX` (6/6) requires exact 6 decimals |
| Recovery scope | Only `cctp-stellar-sepolia-usdc-v1` (`ReferenceDeposit`, `86,400s` timelock). Other routes have `recovery: false` |

## Related Documents

- [system.md](./system.md)
- [contract-interfaces.md](./contract-interfaces.md)
- [data-model.md](./data-model.md)
- [trust-boundaries.md](./trust-boundaries.md)
