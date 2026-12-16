# Treasury Architecture

An Orbitra treasury manages cross-chain asset movements between Stellar
Testnet and Ethereum Sepolia without giving custody to off-chain services
or automated agents.

## Custody and Control Boundaries

```text
[Agent / Planner] --(Planner::propose under Grant)--> [treasury-policy]
                                                            ^
[Human Admin] ------(approves BoundIntent::digest)----------+
                                                            |
                                                            v
[Stellar Testnet] ==(CCTP / LayerZero V2 / Axelar ITS)==> [Ethereum Sepolia]
                                                          OrbitraVault +
                                                          ReferenceDeposit
```

- Policy gate: `treasury-policy` requires human Admin approval of the exact
  `BoundIntent::digest` before treasury funds can be dispatched.
- No off-chain custody: Neither the backend DB nor AI agents can move funds
  directly. Off-chain services can index state, prepare proposals, and
  relay authorized transactions.
- Recoverable Sepolia ingress: `cctp-stellar-sepolia-usdc-v1` deposits enter
  `OrbitraVault` + `ReferenceDeposit`, giving the Beneficiary explicit `retry`
  and timelocked `reclaim` (`86400s`) recovery.

## Asset Models by Rail

Each supported asset follows the settlement semantics of its cross-chain rail:

- USDC (Circle CCTP): Native transfers via `cctp-stellar-sepolia-usdc-v1` and
  `cctp-sepolia-stellar-usdc-v1`. Stellar-to-Sepolia transfers enforce
  `gross % 10 == 0` and apply 7->6 decimal normalization.
- ORBLZ (LayerZero V2 OFT): `oft-stellar-sepolia-orblz-v1` (`40600 -> 40161`)
  uses lock-and-remote-OFT semantics, with no arbitrary minting without locked
  backing.
- ORBAX (Axelar ITS): `its-stellar-sepolia-orbax-v1` performs canonical
  interchain token transfers (`stellar-2026-q1-2 -> ethereum-sepolia`).

## Mode Scope

Local verification runs on frozen fixtures (`ORBITRA_MODE=LOCAL`). Live
testnet treasury deployment requires gates G2-G4.
