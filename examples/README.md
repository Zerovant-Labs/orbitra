# Tallyrail Examples

Standalone Rust and TypeScript clients for querying health and routes, submitting cross-chain treasury settlement intents, and inspecting existing intents against a Tallyrail API instance.

## Clients

Two example clients share the same command surface:

- Rust (`examples/rust`):

```bash
cargo run --manifest-path examples/rust/Cargo.toml -- <cmd>
```

- TypeScript (`examples/typescript/quickstart.ts`):

```bash
node --experimental-strip-types examples/typescript/quickstart.ts <cmd>
```

## Supported Commands

| Command | Description |
|---|---|
| `health` | Checks API availability and readiness. |
| `routes` | Queries configured cross-chain settlement routes. |
| `quickstart` | Creates a settlement intent using the canonical Stellar Testnet USDC asset and tracks execution. |
| `proposal` | Same flow as `quickstart`, starting from an agent proposal (`ORBITRA_DELEGATION_ID` when live). |
| `inspect` | Inspects an existing settlement intent specified by `ORBITRA_INTENT_ID`. |

`quickstart` and `proposal` report success only after the final receipt matches the request. Otherwise they exit 1 with a typed error (`code`, `retryable`, `nextStep`).

## Settlement receipt (read-only)

`typescript/settlement.ts` answers, for one Stellar testnet burn hash: did the USDC arrive, was the deposit completed, who controls the money, and what is next. No wallet or session. Public testnet; unaudited; test assets only.

Offline, from the recorded case (no network, no API):

```bash
node --experimental-strip-types examples/typescript/settlement.ts 4b79d7f91dd1eb18b3b10a351fb918367eed4052d22665c457f3984704920981 --offline
```

Expected output:

```text
source    4b79d7f91dd1eb18b3b10a351fb918367eed4052d22665c457f3984704920981 (RECORDED, observed 2026-12-25T17:05:08Z)
evidence  COMPLETE
arrived   yes, 1.500000 USDC funded on the destination
action    REJECTED, 2 attempt(s), code 15, 15; deposited 0.000000 USDC
control   BENEFICIARY 0x06408059f448f2d12ad66e95e17d1411c34be296 on chain 11155111: 1.500000
next      DO_NOT_PAY_AGAIN_REVIEW
checked   response fields only; no chain reads
```

Drop `--offline` to ask an API at `ORBITRA_API_URL` (default `http://127.0.0.1:8080`). The script parses the response; it does not re-verify any chain. Exit 0 means complete evidence, 2 means incomplete (never a reason to pay again), 1 means no answer. A second recorded case, a deposit that succeeded, is `d468fe5fa5da2a665350b41d75d605b0fa50fa6f6c743e426c5d81300b17e4a9`.

## Local Stack and Runtime Modes

Start the local PostgreSQL 17 foundation stack (`postgres:17.12-bookworm` via `compose.yaml`) when running locally:

```bash
docker compose --profile foundation up -d
```

Use `.env.example` as a reference for required settings. Never commit `.env`.

Runtime mode behavior:

- `ORBITRA_MODE=LOCAL`: Uses synthetic fixtures for development only.
- `ORBITRA_MODE=TESTNET`: Fails closed without real wallet/auth configuration, `config/testnet.manifest.json`, and PostgreSQL 17.

## Environment Variables for Live Calls

| Variable | Purpose |
|---|---|
| `ORBITRA_API_URL` | Base API URL, e.g. `https://orbitra.79-137-204-191.nip.io` or `http://127.0.0.1:8086`. |
| `ORBITRA_ORIGIN` | Request `Origin` header expected by the API. |
| `ORBITRA_SESSION_COOKIE` | Authenticated session cookie. Required only for mutating or authenticated endpoints. |
| `ORBITRA_CSRF_TOKEN` | CSRF token associated with the authenticated session (`X-Orbitra-CSRF`). |
| `ORBITRA_TREASURY_ID` | Target treasury identifier. |
| `ORBITRA_ACCOUNT_ID` | Treasury account identifier. |
| `ORBITRA_DELEGATION_ID` | Agent delegation used by a live `proposal`. |
| `ORBITRA_BENEFICIARY` | Sepolia recipient. Required to submit live: the API accepts only a wallet your organization linked by signing in with it. |
| `ORBITRA_POLICY_ID` | Policy identifier applied to the settlement intent. |
| `ORBITRA_INTENT_ID` | Settlement intent identifier required by `inspect`. |

## Canonical Asset ID and Decimals

Examples use the canonical Stellar Testnet USDC asset ID:

```text
stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5
```

Decimal precision differs by chain:

- Stellar Testnet: 7 decimals
- Ethereum Sepolia: 6 decimals

## Running the Clients

Rust:

```bash
cargo run --manifest-path examples/rust/Cargo.toml -- health
cargo run --manifest-path examples/rust/Cargo.toml -- routes
cargo run --manifest-path examples/rust/Cargo.toml -- quickstart
cargo run --manifest-path examples/rust/Cargo.toml -- inspect
```

TypeScript:

```bash
node --experimental-strip-types examples/typescript/quickstart.ts health
node --experimental-strip-types examples/typescript/quickstart.ts routes
node --experimental-strip-types examples/typescript/quickstart.ts quickstart
node --experimental-strip-types examples/typescript/quickstart.ts inspect
```

## Quickstart Behavior

- `quickstart` generates a fresh nonce and `Idempotency-Key` on every run so repeated runs do not collide with HTTP 409.
- When an intent stops at `AWAITING_APPROVAL` waiting for signer approval, `quickstart` exits cleanly instead of polling indefinitely. After approval, run `inspect` with `ORBITRA_INTENT_ID` to check updated status.

## Live Testnet Contracts vs Source Builds

Distinguish live testnet contracts from upgraded local source builds whenever contract source edits have not yet been redeployed. Cross-check active addresses, route parameters, and vault deposit caps against `config/testnet.manifest.json` and the deployed vault configuration.
