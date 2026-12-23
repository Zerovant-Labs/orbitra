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

## Failure path

Timeline polling runs every 5s, backs off to 30s after two minutes, and stops at 30 minutes or hidden tab.

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).
