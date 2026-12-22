# R4 release review (I03)

Disposition: NOT RELEASABLE at b10b454. No signature, no independent review, no publication.

- `node scripts/proof-matrix.mjs verify`: exit 1: RELEASE_STOP on code, schema, contract and Cargo.lock digests; evidence/proof-matrix.json predates later changes and was not regenerated.
- `planning/continuation/validate.py`: exit 1, sealed digest of `planning/operations/configuration.yaml` differs.
- Live/testnet proof, C2 CI and operator trials are absent.
