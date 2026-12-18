# Orbitra SDK Quickstart Examples (`ORBITRA_MODE=LOCAL`)

Self-contained quickstart flows for the TypeScript (`@orbitra/sdk`) and Rust
(`orbitra-sdk`) SDKs using deterministic `ORBITRA_MODE=LOCAL` fixtures. Both
examples execute the same Circle CCTP `cctp-stellar-sepolia-usdc-v1` flow,
enforce canonical string decimals (`"10000000"` gross -> `"995000"` actual,
`"5000"` fee), and poll until terminal `COMPLETED` receipt confirmation.

## TypeScript (`@orbitra/sdk`)

```bash
node --experimental-strip-types examples/typescript/quickstart.ts
node --experimental-strip-types examples/typescript/quickstart.ts inspect
```

Expected `quickstart` output fields:

- `intentId`: `"00000000-0000-4000-8000-000000000777"`
- `status`: `"COMPLETED"`
- `gross`: `"10000000"`
- `actual`: `"995000"`
- `fee`: `"5000"`

Expected `inspect` output fields (`intent`, `timeline`, `receipt`, `recovery`):

- `command`: `"inspect"`
- `intentId`: `"00000000-0000-4000-8000-000000000777"`
- `status`: `"COMPLETED"`
- `timelineCount`: `1`
- `mayRetry`: `false`
- `mayReclaim`: `false`

## Rust (`orbitra-sdk`)

```bash
cargo run --locked -p orbitra
cargo run --locked -p orbitra -- inspect
```

The Rust binary invokes the same `/readyz`, `/api/v1/capabilities`,
`/api/v1/quotes`, `/api/v1/treasuries/{id}/intents`, `/timeline`,
`/receipt`, and `/recovery` endpoints and prints identical string amounts and terminal outcome.

## Environment Modes

- `ORBITRA_MODE=LOCAL`: Runs offline against deterministic local fixture
  responses with no live RPC calls.
- `ORBITRA_MODE=TESTNET`: Connects to deployed Stellar Testnet and Ethereum
  Sepolia infrastructure once provider gates `B01-B04` and `G2-G4` pass.
