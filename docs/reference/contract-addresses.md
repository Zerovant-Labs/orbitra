# Contract addresses

Upstream provider addresses are pinned from official registries; Orbitra treasury and vault deployments remain unpublished in `LOCAL` mode.

## Prerequisites

- Verify contract code hashes against the signed release manifest prior to enabling any route.

## Worked example

- **Circle CCTP V2 Stellar Testnet**: Messenger `CDNG7HXAPBWICI2E3AUBP3YZWZELJLYSB6F5CC7WLDTLTHVM74SLRTHP`, Transmitter `CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY`, Forwarder `CA66Q2WFBND6V4UEB7RD4SAXSVIWMD6RA4X3U32ELVFGXV5PJK4T4VSZ`.
- **Circle CCTP V2 Sepolia**: Messenger `0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA`, Transmitter `0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275`.
- **LayerZero V2 Stellar Testnet Endpoint**: `CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV` (Sepolia `0x6edce65403992e310a62460808c4b910d972f10f`).
- **Axelar ITS Stellar Testnet**: ITS `CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP`, Gateway `CB2JYOOZPHO43R57TC5PXV22QICKIDC5NKRF62BZG2J6JYFUIQPIAYY3`.
- **Orbitra Contracts**: `No published testnet proof yet.` (Deployments occur at G2-G4).

## Expected result

Disabled routes refuse quotes and dispatches until deployment addresses are bound in the verified manifest.

## Failure path

A testnet reset invalidates prior contract IDs and disables affected routes until re-verified.

## Related evidence

No published testnet proof yet.
