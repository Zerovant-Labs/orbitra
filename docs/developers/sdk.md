# SDK guide

Use `@orbitra/sdk` in TypeScript and `orbitra_sdk::Client` in Rust with OpenAPI-generated types.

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

## Failure path

Timeline polling runs every 5s, backs off to 30s after two minutes, and stops at 30 minutes or hidden tab.

## Related evidence

No published testnet proof yet.
