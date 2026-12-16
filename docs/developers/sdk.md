# SDKs

Orbitra provides official client libraries for TypeScript (`@orbitra/sdk`) and Rust (`orbitra-sdk`).

## Shared Conventions

- **Canonical string decimal amounts**: Pass all token amounts as decimal strings (such as `"250.0000000"`). Both SDKs reject floating-point inputs to prevent precision loss and CCTP `gross % 10 == 0` violations.
- **Idempotency**: Supply an explicit idempotency key on mutations so safe retries succeed and mismatched replays fail closed with `409`.
- **Polling (`pollIntent`)**: Polls starting at `5s`, backs off up to `30s`, and stops after `1800s` max elapsed time.

## TypeScript (`@orbitra/sdk`)

```bash
npm install @orbitra/sdk
```

```ts
import { OrbitraClient } from "@orbitra/sdk";

const client = new OrbitraClient({ baseUrl: process.env.ORBITRA_URL! });
const challenge = await client.auth.challenge({ address: stellarAddress });
await client.auth.verify({ address: stellarAddress, signature });

const intent = await client.createIntent(
  { routeId: "cctp-stellar-sepolia-usdc-v1", amount: "100.0000000", recipient },
  { idempotencyKey: "treasury-2026-001" }
);

const finalState = await client.pollIntent(intent.id); // 5s -> 30s, max 1800s
```

## Rust (`orbitra-sdk`)

```bash
cargo add orbitra-sdk
```

```rust
use orbitra_sdk::{CreateIntentRequest, OrbitraClient};

let client = OrbitraClient::new(std::env::var("ORBITRA_URL")?)?;
let intent = client
    .create_intent(
        CreateIntentRequest::new("oft-stellar-sepolia-orblz-v1", "50.0000000", recipient),
        "treasury-2026-002",
    )
    .await?;

let final_state = client.poll_intent(&intent.id).await?;
```
