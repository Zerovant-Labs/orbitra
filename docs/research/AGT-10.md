# AGT-10 isolated x402 sandbox (research, local only)

Status: research fixture. No product code, no signing, no network.

An agent buying from an HTTP 402 merchant is limited by four checks, applied in this order: exact domain match, per-request price ceiling, one-time nonce, cumulative cap. Any failed check is a denial; denial never consumes the nonce or the cap.

Fixture: `tests/e07/AGT-10.json` (domain `merchant.sandbox.invalid`, price ceiling 100, cumulative cap 250). It covers a wrong domain (suffix spoof), replay, price one above the ceiling, one above the cumulative cap, an exact-cap spend and a real-network URL.

No-go conditions: any path where the agent holds an uncontrolled signing key, any way to exceed the cumulative cap (including by splitting requests), any real network use. The sandbox has no signer at all: a payment is only a recorded decision.

Open: no product implementation exists; adopting x402 is a separate scope decision. Results are in `evidence/r4/tasks/T-AGT10.json`.
