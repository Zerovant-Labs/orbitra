# Architecture delta and trust boundaries

Inherit planning/architecture/system.md, planning/security, planning/operations and spec/route-matrix.yaml subject to the corrections in baseline.md. A is one testnet supplier flow. No new bridge, signer service, custody key, consensus or mainnet configuration.

~~~mermaid
flowchart LR
 U[Person and wallet] --> W[Next.js and same origin proxy]
 W --> A[Axum API]
 S[Rust and TS SDK] --> A
 P[Proposal engine] --> A
 A --> DB[(PostgreSQL tenant state and outbox)]
 A -->|prepare only| U
 U -->|exact reviewed signature| T[Stellar treasury policy]
 U -->|assisted funding only| E[Sepolia wallet]
 T --> R[Directional rail contracts]
 R -->|CCTP| V[Sepolia vault]
 R -->|OFT or ITS| M[Destination token]
 E -->|CCTP| F[Stellar forwarder]
 V --> D[Reference deposit]
 V --> B[Beneficiary]
 D --> B
 R --> X[Read only observers]
 V --> X
 M --> X
 F --> X
 X --> DB
 DB --> A
 A --> Q[Scoped receipts]
 Q --> Y[Independent verifier]
~~~

Wallet authority signs exact network calls. Web and SDK inputs remain untrusted. Contracts own authorization and custody. PostgreSQL owns operator decisions, invoices and durable work. Chain state overrides projections for funds. The indexer and API cannot grant signing power. E01 policy and E02 settlement share only L0 frozen types. E03–E05 own protocol decoding. E06 owns service transactions. E07 owns deterministic proposals and verifiers. E08 consumes the typed client and owns user interactions. L0 serializes wire generation, manifests and proof publication.

~~~mermaid
sequenceDiagram
 participant M as Maker
 participant A as API and DB
 participant P as Approvers and policy
 participant X as Observer
 participant V as Vault and beneficiary
 participant F as Finance
 M->>A: Verify supplier, dedupe invoice, freeze plan
 A->>P: Simulate and request exact approvals
 alt Denied or stale
 P-->>A: Rule and observation
 A-->>M: Correct and resubmit before dispatch
 else Threshold and reservation
 P->>P: Dispatch once
 opt Response lost or restart
 A->>X: Recover transaction by durable identity
 X-->>A: Unknown holds exposure until proof
 end
 X->>X: Wait finality and authenticated message
 X-->>A: Record delay or reconciled source
 V->>V: Receive CCTP and segregate measured net
 V->>V: Beneficiary executes in separate transaction
 alt Capacity rejected
 V->>V: Reclaim to beneficiary
 else Other revert
 V->>V: Retry after simulation or reclaim after timeout
 else Applied
 V->>V: Verify credit
 end
 X->>A: Final disposition and amounts
 A->>F: Review verified principal
 F->>A: Accept once or dispute
 A-->>M: Reconciled balance, open remainder and receipt
 end
~~~

Deployment uses existing compose.yaml service boundaries. Browser → HTTPS Caddy → web → private API → isolated PostgreSQL. Indexer independently reads RPC and database. Only the gateway is public. Separate LOCAL, Lab and TESTNET data, cookies, schema, epoch, signing configuration and proof labels. No new live cron signer. See operations/runbook.md for process recovery.

## Inbound attribution experiment

Compare a shared receiver plus event matching with one receiver per approved plan. Select an isolated typed C-address receiver per plan for governed inbound only. Pre-register immutable expected network, transmitter, forwarder, asset, source EOA, burn nonce, plan digest, net range and receiver. Match canonical source burn, full attested message, forwarder transaction, typed hook, destination event sequence and exact token delta. Validate a unique unused nonce and receiver. Reject relayer assertions, pooled balance inference, ambiguous prior deposits and unbound invocation arguments.

A closed ledger observation alone cannot authorize a contract to spend. Require a reviewed, atomic on-chain attribution predicate binding the authenticated message and receiver credit. If no such predicate is proven with the official forwarding interface, **hold SET-01 and J07 deployment**. Preserve assisted funding and the isolated Lab only. Compare identical concurrent deposits, wrong receiver, missing trustline, frozen asset, unsolicited balance, storage restoration, sponsored fees and replay. No sweep of unallocated funds.

## Threat and rollback rules

Persist no wallet secrets or signed bearer URLs. Treat webhooks as hints. Verify account bindings again on wallet, session, org, network or epoch switch. Reject unauthorized object and bulk access at API and database. Never derive signing power from an invitation. Isolate administrator changes, supplier proof and finance review from makers. Default agent proposal-only, no arbitrary callback or signing. Prevent double application by contract claim identity and unique journal identity. Maintain previous code hashes, ABI readers, proof formats and recovery URLs until every old liability is independently reconciled. Changing an address is a new manifest revision and release review.
