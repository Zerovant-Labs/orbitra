# Money, Fees, and Finality

Orbitra enforces deterministic decimal normalization, strict backing rules,
and clear expectations around bridge finality and timelocked recovery.

## Decimal Normalization (CCTP 7->6)

Stellar USDC uses 7 decimal places, whereas Ethereum Sepolia USDC uses 6
decimal places. On `cctp-stellar-sepolia-usdc-v1`, Orbitra applies 7->6
decimal normalization, dropping sub-micro fractional precision at rest.

To avoid silent fractional dust loss, Orbitra validates `gross % 10 == 0`
before dispatch:

```text
require(gross % 10 == 0)    // reject sub-micro remainder in 7-decimal Stellar USDC
sepolia_amount = gross / 10 // exact 6-decimal representation at rest
```

On the reverse route (`cctp-sepolia-stellar-usdc-v1`), 6-decimal Sepolia
USDC converts cleanly to 7-decimal Stellar USDC without sub-micro truncation.

## Supply and Backing Invariants

- USDC (Circle CCTP): Native cross-domain USDC burn-and-mint.
- ORBLZ (LayerZero V2 OFT, `oft-stellar-sepolia-orblz-v1`, `40600 -> 40161`):
  Lock-and-remote-OFT semantics; remote supply requires locked backing, with
  no arbitrary minting without locked backing.
- ORBAX (Axelar ITS, `its-stellar-sepolia-orbax-v1`, `stellar-2026-q1-2 -> ethereum-sepolia`):
  Canonical interchain token transfer preserving canonical supply accounting.

## Fees and Finality

- Network and protocol fees: Transfers pay Stellar Testnet fees in XLM,
  Sepolia gas in Sepolia ETH (including `OrbitraVault` / `ReferenceDeposit`
  calls), and any route-specific Circle CCTP, LayerZero V2, or Axelar fees.
- Finality: Cross-chain completion depends on source chain finality and the
  underlying rail's attestation or verification path, not an Orbitra SLA.
- Recovery timelock: The `ReferenceDeposit` `reclaim` window is fixed at 24
  hours (`86400s`); `retry` is available immediately while unsettled or failed.

Accounting checks run on frozen fixtures in `ORBITRA_MODE=LOCAL`. Live
testnet execution requires gates G2-G4.
