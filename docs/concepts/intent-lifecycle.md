# Intent lifecycle

Orbitra tracks 8 coupled sub-machines (`proposal`, `reservation`, `source`, `delivery`, `receipt`, `action`, `recovery`, `policy`) into a deterministic public status.

## Prerequisites

- Transitions apply only when prior state, actor authority, network, and causal predecessors match `transitions.yaml`.

## Worked example

Happy path (`success.json`):
`DRAFT` -> `AWAITING_APPROVAL` -> `AUTHORIZED` -> `RESERVED` -> `FINALIZED` -> `PENDING` -> `RECEIVED` -> `ACTION_PENDING` -> `COMPLETED`.

## Expected result

Each state transition emits one immutable audit record and balanced double-entry ledger postings keyed by `postingKey`.

## Failure path

If a wallet broadcast response drops, the intent enters `SUBMISSION_UNKNOWN`. Operators must inspect chain state using the original hash and never sign a replacement nonce while ambiguous.

## Related evidence

No published testnet proof yet. Fixture timelines are viewable on `/demo`.
