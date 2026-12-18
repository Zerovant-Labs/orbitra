# Contributing to Orbitra

Run `bash scripts/doctor.sh` and `bash scripts/check-schema.sh` after cloning to confirm toolchain versions and spec synchronization.

## Local Verification Workflow

- Verify schema and codegen parity whenever touching `spec/`, `packages/generated-types/`, or `crates/rail-common/`:
  `bash scripts/check-schema.sh`
- Run full multi-track validation before opening a pull request:
  `ORBITRA_RUN_PLAYWRIGHT=1 bash scripts/verify-worker.sh ALL`
- Run bidirectional coverage and security hygiene checks:
  `bash scripts/audit-coverage.sh && bash scripts/audit-coverage.sh --self-test && bash scripts/scan-secrets.sh`

## Pull Request and CI Policy

- Keep changes scoped and map every new file path in `config/ci-risk.json` so `.github/workflows/review.yml` can classify risk (`C0`, `C1`, `C2`).
- Run `bash scripts/test-classifier.sh` after updating `config/ci-risk.json`, `scripts/classify.py`, or workflow definitions.
- Do not commit secrets, `.env` files, private keys, or real-fund configurations. Keep default development in `ORBITRA_MODE=LOCAL` unless executing gated `TESTNET` harnesses under `scripts/testnet/`.
