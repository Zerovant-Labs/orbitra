# End-to-end sequences
Each arrow references the interaction whose input and confirmation are defined in interfaces/sdk.md and financial/transitions.yaml. Submission registration is separate from confirmation. Operator deposits test assets only under batch authorization.

## Onboard
```mermaid
sequenceDiagram
  Member->>API: challenge, verify and createTreasury
  Wallet->>Policy: initialize admins and link verified accounts
  Indexer->>App: authority observed, open Policies
```

## Activate
```mermaid
sequenceDiagram
  Admin->>API: createPolicy and simulate
  Wallet->>Policy: activate next version
  Indexer->>App: show final version and limits
```

## Proposal
```mermaid
sequenceDiagram
  Planner->>API: read balances, delegation and quote
  Operator->>API: createIntent and evaluate
  Admin->>Policy: approve digest
```

## Denied
```mermaid
sequenceDiagram
  Operator->>Policy: reserve beyond daily cap
  Policy->>Wallet: reject with no debit
  API->>App: DENIED and audit
```

## Dispatch
```mermaid
sequenceDiagram
  Operator->>Policy: reserve and dispatch via wallet
  Policy->>Provider: authorized debit
  Indexer->>App: SUBMITTED then FINALIZED
```

## Delay
```mermaid
sequenceDiagram
  Observer->>Provider: query message
  Provider->>Observer: proof unavailable
  Observer->>App: DELAYED, preserve transit
```

## Receipt
```mermaid
sequenceDiagram
  Operator->>Vault: relay attested Circle bytes
  Vault->>Vault: verify exact USDC delta and fund
  Indexer->>App: RECEIVED and action due
```

## Success
```mermaid
sequenceDiagram
  Beneficiary->>Vault: execute attempt one
  Vault->>Reference: credit exact deposit
  Indexer->>App: COMPLETED and ledger
```

## Failure
```mermaid
sequenceDiagram
  Beneficiary->>Vault: execute above capacity
  Reference->>Vault: reject and retain claim
  Indexer->>App: RECOVERABLE
```

## Retry
```mermaid
sequenceDiagram
  Beneficiary->>Vault: execute next attempt
  Vault->>Reference: same beneficiary and amount
  Indexer->>App: confirmed result or retained claim
```

## Reclaim
```mermaid
sequenceDiagram
  Beneficiary->>Vault: reclaim full slot
  Vault->>Beneficiary: pay exact USDC once
  Indexer->>App: RECLAIMED and export
```

## Restart
```mermaid
sequenceDiagram
  Indexer->>DB: load checkpoint
  Indexer->>Chain: overlap and verify evidence
  Indexer->>DB: deduplicate and commit delta
```
