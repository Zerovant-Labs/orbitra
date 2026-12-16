# Quickstart

Run Orbitra in `ORBITRA_MODE=LOCAL` using frozen schemas and deterministic fixtures.

## Prerequisites

- Node `22.22.0`, `pnpm@10.32.1`, Rust `1.100.1`, and PostgreSQL `17.12` for full backend checks.
- Confirm `config/local.json` sets `mode: "LOCAL"` and `routesEnabled: []`.

## Worked example

```bash
pnpm --filter @orbitra/web typecheck
pnpm --filter @orbitra/web test
bash scripts/verify-worker.sh E08
```

```ts
import { Orbitra } from "@orbitra/sdk";

const sdk = new Orbitra();
// Foundation stub throws OrbitraUnavailableError (DEPENDENCY_UNAVAILABLE) in LOCAL mode.
```

## Expected result

Typecheck and unit tests pass with zero unverified live route claims.

## Failure path

Calling `sdk.capabilities()` in the local foundation returns `OrbitraUnavailableError` (`DEPENDENCY_UNAVAILABLE`) until backend endpoints are enabled.

## Related evidence

No published testnet proof yet. See [Local development](/docs/operators/local-development) for environment configuration.
