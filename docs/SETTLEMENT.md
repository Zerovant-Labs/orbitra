# Settlement Lifecycle

Tallyrail treats "the bridge delivered tokens" and "the financial outcome completed" as two different facts. This page explains how an intent moves through settlement and how its public status is derived.

## Bridge delivery vs completed settlement

- **Delivery** means the provider (Circle, LayerZero, Axelar) carried the transfer to the destination chain.
- **Receipt** means Tallyrail observed the actual amount arrive, after fees and rounding.
- **Completion** depends on the operation:
  - `TRANSFER` (LayerZero, Axelar, inbound CCTP): completed when delivery and receipt are confirmed with an actual received amount.
  - `TRANSFER_AND_ACTION` (outbound CCTP + `REFERENCE_DEPOSIT`): completed only when the destination action succeeded and the vault claim is `SPENT`. Funds that arrive but whose action fails are *not* completed.

A quote is never a settlement. Missing evidence is `UNKNOWN`, not success and not confirmed failure.

## Public status values

The canonical `Status` enum (`spec/domain-types.yaml`):

`DRAFT`, `DENIED`, `AWAITING_APPROVAL`, `AUTHORIZED`, `RESERVED`, `PREPARED`, `SUBMISSION_UNKNOWN`, `SUBMITTED`, `FAILED_SOURCE`, `FINALIZED`, `PENDING`, `DELAYED`, `DELIVERED`, `RECEIVED`, `ACTION_PENDING`, `ACTION_FAILED`, `RECOVERABLE`, `RETRY_PENDING`, `COMPLETED`, `RECLAIMED`, `RECONCILIATION_REQUIRED`, `CANCELLED`, `EXPIRED`.

Transitions are listed with actor, evidence, budget effect and event name in `spec/transitions.yaml`.

### How the status is derived

The indexer keeps separate machines (source attempt, delivery, receipt, action, recovery claim) and derives one public status in `crates/indexer/src/ingest.rs` (`status()`), highest priority first:

1. `RECONCILIATION_REQUIRED` if reconciliation is flagged or the receipt is disputed.
2. `RECLAIMED` if the recovery claim was reclaimed.
3. `COMPLETED` if (`REFERENCE_DEPOSIT`) the action completed and the claim is `SPENT`, or (`TRANSFER`) delivery is delivered, receipt is received and an actual amount is recorded.
4. `RETRY_PENDING`, then `RECOVERABLE`, `ACTION_FAILED`, `ACTION_PENDING`.
5. `RECEIVED`, `DELIVERED`, `DELAYED`, `PENDING` from the delivery and receipt stages.
6. `FAILED_SOURCE`, `FINALIZED`, `SUBMITTED`, `SUBMISSION_UNKNOWN` from the source attempt.
7. Earlier states (`PREPARED`, `RESERVED`, `AUTHORIZED`, `AWAITING_APPROVAL`, `DENIED`, `DRAFT`, `CANCELLED`, `EXPIRED`) come from the proposal and reservation machines.

## Outbound flow (policy-controlled)

1. A proposal is created (by a human or a bounded agent) and evaluated against the active policy version.
2. Required admins approve the exact intent digest on `TreasuryPolicy`.
3. An operator reserves the amount (budget held) and dispatches; dispatch moves held amount into daily and cumulative counters and calls the rail contract.
4. The indexer follows source finality, provider delivery and destination receipt from independent RPC and provider status sources.
5. For CCTP + `REFERENCE_DEPOSIT`, the beneficiary executes the action on Sepolia; otherwise receipt completes the transfer.
6. Ledger entries are appended (append-only); discrepancies surface as `RECONCILIATION_REQUIRED`.

Submission with an unknown result is `SUBMISSION_UNKNOWN` and is never blindly retried.

## Reconciliation

- PostgreSQL is a projection and bookkeeping store; it never authorizes token movement. Authority is on-chain.
- The indexer ingests chain and provider events with durable checkpoints, an outbox, and deduplication keyed by tenant, subject, transition and evidence id.
- `GET /api/v1/treasuries/{treasuryId}/ledger` exposes entries and discrepancies; `.../audit-events` and `.../reports` expose audit history and exports.
- Actual received amount (not the quote) is what is reconciled; fees are recorded separately.

## Worked examples (live testnet evidence)

### Successful outbound settlement (`L03`)

`1.0000000 USDC` dispatched on Stellar, received on Sepolia through `OrbitraVault.receiveCctp`, executed into `ReferenceDeposit`, then withdrawn by the beneficiary.
Status path: `SUBMITTED` -> `FINALIZED` -> `DELIVERED` -> `RECEIVED` -> `ACTION_PENDING` -> `COMPLETED`.
Transactions: dispatch [`fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a`](https://stellar.expert/explorer/testnet/tx/fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a), `receiveCctp` [`0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e`](https://sepolia.etherscan.io/tx/0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e), `execute` [`0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1`](https://sepolia.etherscan.io/tx/0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1), `withdraw` [`0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f`](https://sepolia.etherscan.io/tx/0x32b56805c4ef5521b10e00c2c866daaa51db789016ece0cfd5d7c62d5456fe7f).

### Rejected transaction (`L05`)

Rejections are enforced on-chain, not in the UI. Evidence has two parts:

- **Read-only Soroban simulations** (`--send=no`, nothing broadcast) against active `Policy(4)` at ledger `6317915`: `approve(gross=40000001)` -> `Contract, #6` (Amount, dust); `approve(minimum=50000 < 100000)` -> `Contract, #7` (Budget); `reserve(gross=40000000 unapproved)` -> `Contract, #8` (Approval). These do not test the `per_intent` cap.
- **Submitted L1 reverts on Sepolia** (`status 0x0`): duplicate `OrbitraVault.receiveCctp` [`0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4`](https://sepolia.etherscan.io/tx/0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4) and non-endpoint `OrbitraTestOFT.lzReceive` [`0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299`](https://sepolia.etherscan.io/tx/0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299).

A denied proposal is terminal `DENIED` with no dispatch and no budget consumed.

### Recoverable destination action (`L04`)

`2.0000000 USDC` dispatched; Sepolia received it into the vault; `execute` was rejected by `ReferenceDeposit` because the deposit exceeded its capacity, so the claim became `RECOVERABLE` and the funds stayed in the vault.
Status path: ... `RECEIVED` -> `ACTION_PENDING` -> `ACTION_FAILED` -> `RECOVERABLE`.
Transactions: dispatch [`dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7`](https://stellar.expert/explorer/testnet/tx/dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7), `receiveCctp` [`0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf`](https://sepolia.etherscan.io/tx/0xabd36f187cd0aff433754566d6e88c3262ea871a9536f9ffef0013596aaec6cf), rejected `execute` [`0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832`](https://sepolia.etherscan.io/tx/0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832).

### Reclaimed settlement (`L04`, continued)

The beneficiary called `reclaim` and received the exact funded amount once: [`0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc`](https://sepolia.etherscan.io/tx/0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc). Final status `RECLAIMED`. The original bridge transfer is not reversed; funds simply leave the vault to the beneficiary. See [RECOVERY.md](RECOVERY.md).

### Transfer-only routes (`L06`, `L07`)

LayerZero `0.1000000 ORBLZ` (`1000000` -> `100000` minted) and Axelar `1.000000 ORBAX` (`1000000` minted) complete as `TRANSFER` once delivery and an actual received amount are confirmed. They have no destination action and no recovery path. Links are in [SUPPORTED_ROUTES.md](SUPPORTED_ROUTES.md).

## Limits of this evidence

Live runs are single testnet executions on shared test infrastructure with a single test admin key (see `L01` limitations). They demonstrate behavior; they are not load, uptime or security guarantees.
