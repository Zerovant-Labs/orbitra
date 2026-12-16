# LayerZero OFT V2

LayerZero OFT V2 locks `ORBLZ` on `stellar:testnet` (EID `40600`) and mints 6-decimal `ORBLZ` on Sepolia (EID `40161`).

## Prerequisites

- Exactly `100.0000000 ORBLZ` issued to the isolated test treasury; zero discretionary mint on Sepolia.
- Verified bilateral peers, working DVNs, and `zro_fee = 0` native XLM quote.

## Worked example

Locking `10000000` Stellar subunits (7 decimals) emits `PacketSent` with GUID and mints exactly `1000000` Sepolia units (6 decimals).

## Expected result

Escrow locked balance equals remote OFT supply plus verified in-flight units.

## Failure path

Unknown peers, dead DVNs, dust amounts, or unauthorized mint attempts keep the route disabled without emitting a packet.

## Related evidence

No published testnet proof yet. External scan links are omitted pending Blocker B02.
