# Intent lifecycle

Tallyrail tracks 8 coupled sub-machines (`proposal`, `reservation`, `source`, `delivery`, `receipt`, `action`, `recovery`, `policy`) into a deterministic public status.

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

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
