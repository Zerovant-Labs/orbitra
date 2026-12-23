# Version matrix

As of 2026-12-23. Each column is a separate claim. "Merged" means on `main` at `bca8a5d` (PR 39). Nothing below is independently accepted.

| Component | Version | Merged | Locally tested | Deployed | Exercised on testnet | Accepted |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| Source (R4) | `bca8a5d` | Yes | R4 local records in [`evidence/lead/r4/`](../evidence/lead/r4/) | Not as a release | Policy contract only (below) | No: [release review](../evidence/lead/r4/release.md) says NOT RELEASABLE at `b10b454` |
| Backend | workspace `0.1.0` | Yes | R4 task records in [`evidence/r4/tasks/`](../evidence/r4/tasks/) | Revision on the public host not recorded | R2.1 cases `L01`-`L08`; R3 partial | No |
| Web | workspace package | Yes | Same records | Revision on the public host not recorded | R2.1 and partial R3 | No |
| SDK | API `1.4.0`, private packages | Yes | Same records | Not published | Not recorded for `1.4.0` | No |
| Manifest | `R2.1`, spec digest `e031886a...` | Yes | n/a | [`config/testnet.manifest.json`](../config/testnet.manifest.json) | `L01`-`L08` | R2.1 record only |
| Contracts R2.1 | see [addresses](reference/contract-addresses.md) | Yes | Yes | Yes | [`L01`-`L08`](../evidence/lead/live/) | R2.1 record only |
| Contracts R3 | isolated policy `CDSJ2VM6...` | Yes | Yes | Partial | `L-R3-01` to `L-R3-13` pending, some partial | No |
| `TreasuryPolicy` R4, run 1 | `CD3F2BX...`, WASM `4c321196...` | Yes (source `a021680`) | n/a | Yes, policy only | `pin_wasm`, outsider pause refused at simulation ([record](../evidence/lead/r4/testnet-policy.md)) | No |
| `TreasuryPolicy` R4, run 2 | `CAMUPS6...`, same WASM | Record on branch, not on `main` | n/a | Yes, policy only | `pin_wasm`, admin pause and unpause, outsider refused at simulation ([record](../evidence/e01/testnet/deployment.md)) | No |
| Proof matrix | [`evidence/proof-matrix.json`](../evidence/proof-matrix.json) | Yes | `verify` fails: `RELEASE_STOP`, digests predate later changes | n/a | n/a | No |

R4 has no rail contract, no Sepolia deployment and no transfer on testnet. The branch records one [policy upgrade and rollback rehearsal](../evidence/e01/testnet/upgrade-rehearsal.md) with one admin key and no holds or claims.

Pending on branch `work/testnet-completion` (PR 42, not merged): the `/judge` preview, `/verify`, status page health reporting, and audit fixes listed in [LIMITATIONS](LIMITATIONS.md#5-audit-finding-dispositions).
