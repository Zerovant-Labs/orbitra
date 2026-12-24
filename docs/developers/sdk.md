# SDK guide

Use `@orbitra/sdk` in TypeScript and `orbitra_sdk::Client` in Rust with OpenAPI-generated types.

The R4 SDKs report API version `1.4.0` (`SDK_API_VERSION`). They add governance, limits, risk, evidence, invoice, mandate, inbound, settlement plan, routing, agent tool, funding and forecast operations. They are private workspace packages, tested only against local fixtures.

## Prerequisites

- Same-origin HTTPS base URL (except localhost) and `timeoutMs: 10000`.
- In the local foundation, `Orbitra.capabilities()` throws `OrbitraUnavailableError`.

## Worked example

```ts
import { Orbitra, OrbitraUnavailableError } from "@orbitra/sdk";

const client = new Orbitra();
try {
  await client.capabilities();
} catch (err) {
  if (err instanceof OrbitraUnavailableError) {
    console.error(err.code); // "DEPENDENCY_UNAVAILABLE"
  }
}
```

## Expected result

GET requests retry at most twice with jitter respecting `Retry-After`. Writes never auto-retry.

Incident methods are `incidents`, `assignIncident` and `resolveIncident` in TypeScript. They follow `spec/openapi.yaml`. The server serves only `incidents` (read-only list). `assignIncident` and `resolveIncident` have no route, so they fail with `NOT_FOUND`. A deployment built without the list route also answers `NOT_FOUND`.

## Receipt verifier

`orbitra-verify`, a binary in the Rust SDK crate, has two commands:

```bash
cargo run -p orbitra-sdk --bin orbitra-verify -- offline <bundle.json> --now <RFC3339Z>
cargo run -p orbitra-sdk --bin orbitra-verify -- recheck <bundle.json> <https://endpoint>...
```

`offline` checks bundle integrity only. `recheck` asks the endpoints again. Plain `http` is accepted for loopback hosts only. To authenticate, set `ORBITRA_SESSION` (the `__Host-orbitra` cookie value) and `ORBITRA_SESSION_ORIGIN` in the environment; the session is sent to that origin only. Exit codes: `0` confirmed, `1` findings or conflict, `2` usage or bad bundle, `3` pending or unknown. No live HTTPS endpoint has been checked with it.

## Failure path

Timeline polling runs every 5s, backs off to 30s after two minutes, and stops at 30 minutes or hidden tab.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
