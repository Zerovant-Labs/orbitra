# Version matrix

As of 2026-12-25. Each column is a separate claim. "Merged" means on `main` (PR 49, `6f08401`), including the reclaim and retry fixes. Nothing below is independently accepted.

| Component | Version | Merged | Locally tested | Deployed | Exercised on testnet | Accepted |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| Source (`main`) | `6f08401` (PR 49) | Yes | [final pass status](testing/final-pass-status.md) covers the earlier `c6f3806` | Revision on the public host not recorded | Web CCTP runs on earlier builds | No |
| Source (R4) | `991db62` (PR 45) | Yes | R4 local records in [`evidence/lead/r4/`](../evidence/lead/r4/) | Not as a release | Policy contracts and one CCTP round trip (below) | No: [release review](../evidence/lead/r4/release.md) says NOT RELEASABLE at `b10b454` |
| Backend | workspace `0.1.0` | Yes | R4 task records in [`evidence/r4/tasks/`](../evidence/r4/tasks/) | Revision on the public host not recorded | R2.1 cases `L01`-`L08`; R3 partial | No |
| Web | workspace package | Yes | Same records | Revision on the public host not recorded | R2.1 and partial R3 | No |
| SDK | API `1.4.0`, private packages | Yes | Same records | Not published | Not recorded for `1.4.0` | No |
| Manifest (R2.1, historical) | `R2.1`, spec digest `e031886a...` | Yes | n/a | [`config/testnet.r2.1.manifest.json`](../config/testnet.r2.1.manifest.json) | `L01`-`L08` | R2.1 record only |
| Manifest (current) | `revision` still `R2.1`, spec digest `ccbe3abf...` | Yes | `verify-evidence` covers only the R2.1 copy | [`config/testnet.manifest.json`](../config/testnet.manifest.json) | Web CCTP runs, 2026-12-23 and 2026-12-24 ([record](testing/web-verification.md)) | No |
| Contracts R2.1 | see [addresses](reference/contract-addresses.md) | Yes | Yes | Yes | [`L01`-`L08`](../evidence/lead/live/) | R2.1 record only |
| Contracts R3 | isolated policy `CDSJ2VM6...` | Yes | Yes | Partial | `L-R3-01` to `L-R3-13` pending, some partial | No |
| `TreasuryPolicy` R4, run 1 | `CD3F2BX...`, WASM `4c321196...` | Yes (source `a021680`) | n/a | Yes, policy only | `pin_wasm`, outsider pause refused at simulation ([record](../evidence/lead/r4/testnet-policy.md)) | No |
| `TreasuryPolicy` R4, run 2 | `CAMUPS6...`, same WASM | Yes | n/a | Yes, policy only | `pin_wasm`, admin pause and unpause, outsider refused at simulation ([record](../evidence/e01/testnet/deployment.md)) | No |
| R4 CCTP round trip | policy `CAW3EVJ...`, rail `CAOD6X2...`, vault `0x9187...` | Source `5567fe0` | n/a | Yes, contracts only | Both CCTP directions, capacity rejection and reclaim, by CLI ([record](../evidence/e01/testnet/cctp-live.md)) | No |

R4 had no LayerZero or Axelar proof on 2026-12-25. A run through the web app, API and indexer on testnet is in the [web verification record](testing/web-verification.md); it is not release evidence. There is one [policy upgrade and rollback rehearsal](../evidence/e01/testnet/upgrade-rehearsal.md) with one admin key and no holds or claims.

The web runs include one recovery retry and one Sepolia to Stellar transfer with no manual step, both on 2026-12-24 with a scripted wallet. The retry used a second API and indexer. The signed [`web-release.json`](../evidence/e01/testnet/web-release.json) predates both and does not cover them.

Added 2026-12-26, not on `main`: the `integration/full-orbit` work completed one LayerZero and one Axelar transfer from a local web instance on new rails ([record](testing/web-verification.md#layerzero-and-axelar-in-the-web-app-2026-12-25-and-2026-12-26-utc)). It is not release evidence.

PR 42 and PR 43 merged the `/judge` preview, `/verify`, status page health reporting and the audit fixes listed in [LIMITATIONS](LIMITATIONS.md#5-audit-finding-dispositions). Their deployment to the public host is not recorded.
