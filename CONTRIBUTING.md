# Contributing to Tallyrail

Run `bash scripts/doctor.sh` and `bash scripts/check-schema.sh` after cloning to confirm toolchain versions and frozen R2.1 spec synchronization.

## Local Verification Workflow

- Verify frozen R2.1 schema and codegen parity whenever touching `spec/`, `packages/generated-types/`, or `crates/rail-common/`:
  `bash scripts/check-schema.sh`
- Validate R3 OpenAPI extension (`docs/developers/openapi-r3.yaml`), TS/Rust SDKs, and R3 evidence validator:
  `pnpm --filter @orbitra/sdk test`
  `cargo test --offline -p orbitra-sdk -j 1`
  `node --test tests/e08/verify-evidence-r3.test.mjs`
- Run PostgreSQL 17 RLS and restart-hydration checks:
  `bash scripts/test-db.sh`
- Run bidirectional coverage, classifier, and secret checks:
  `bash scripts/audit-coverage.sh && bash scripts/audit-coverage.sh --self-test && bash scripts/test-classifier.sh && bash scripts/scan-secrets.sh`

## Pull Request and CI Policy

- Keep changes scoped and map every new directory/file path in `config/ci-risk.json` so `.github/workflows/review.yml` classifies risk accurately (`C0`, `C1`, `C2`).
- Do not modify historical `evidence/lead/` R2.1 artifacts when working on R3; store new R3 evidence exclusively under `evidence/r3/`.
- Do not commit secrets, `.env` files, private keys, seed phrases, internal scratch files, or mainnet configurations. Keep default development in `ORBITRA_MODE=LOCAL` unless executing gated `TESTNET` harnesses under `scripts/testnet/`.
