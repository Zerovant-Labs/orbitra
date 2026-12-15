# Orbitra

One treasury. Multiple chains.

Orbitra is a policy-controlled cross-chain settlement project. This baseline gives eight executors buildable workspaces, generated interface types, deterministic fixtures and scoped verification. Treasury operations, provider dispatch, payments and production modes are unavailable in the foundation.

## Work on your branch

Follow the signed Host A handoff on `control/handoff` and your [executor assignment](planning/execution/assignments). Install Rust 1.100.1 with the `wasm32v1-none` target, Node 22.22.0, pnpm 10.32.1, Python 3.14, Git and jq. E02 and E04 run `bash scripts/install-contract-tools.sh` to install the pinned Foundry 1.5.1 and Solidity 0.8.30 binaries. E06 needs PostgreSQL 17 or a working Docker daemon for the disposable database check.

```bash
bash scripts/bootstrap.sh
bash scripts/doctor.sh E01
bash scripts/verify-worker.sh E01
```

Use your assigned executor ID in place of E01. Activate `source scripts/worker-env.sh E01` from the repository root before starting local services. The worker slot selects a unique Compose project, local port group and build directory. The API serves `/healthz` and returns HTTP 503 from `/readyz` until backend readiness lands. Start the web scaffold with `pnpm --filter @orbitra/web dev --hostname 127.0.0.1 --port "$ORBITRA_WEB_PORT"`.

Testnet routes and affected integration work remain gated by the recorded provider checks. See the [planning status](planning/PLAN-STATUS.md) and [contributing instructions](CONTRIBUTING.md).
