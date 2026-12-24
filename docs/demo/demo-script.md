# Walkthrough: 3 minutes

No wallet needed. Testnet only, unaudited. The recorded version is
[Orbitra-Product-Demo.mp4](../assets/demo/Orbitra-Product-Demo.mp4) (1:47, machine voice).

Site: `http://localhost:3000` or your deployment of `main`. The public site must be redeployed before
`/judge` and `/verify` work there.

## Before you start

- Run the web in `TESTNET` mode, or `/demo` hides the web app transactions.
- Open two tabs: the Stellar dispatch and the Sepolia deposit below. Etherscan may ask for a human check.
- Do not start a live transfer on stage: Sepolia finality takes 13 to 20 minutes.

## Walkthrough

| Time | Click | Say |
|---|---|---|
| 0:00 | `/` | Policy-controlled treasury payments from Stellar Testnet to Ethereum Sepolia. Test tokens, not audited. |
| 0:20 | Scroll to **When a deposit fails** | The bridge can succeed and the deposit can still fail. The funds stay claimable. |
| 0:40 | `/judge`: type `25001`, **Check policy** | This flow is simulated. The policy refuses an amount over the cap. |
| 0:55 | Type `10000`, **Check policy**, **Approve as Approver A**, **Approve as Approver B** | Two approvers approve that exact payment. |
| 1:15 | **Run the deposit (capacity is full)**, **Reclaim to beneficiary** | The deposit fails and the beneficiary takes the funds back. |
| 1:30 | **Recorded transactions** tab | Real testnet runs through the web app, signed by a scripted wallet. |
| 1:50 | Stellar tab: [dispatch](https://stellar.expert/explorer/testnet/tx/d468fe5fa5da2a665350b41d75d605b0fa50fa6f6c743e426c5d81300b17e4a9) | 1 USDC left the treasury contract. |
| 2:05 | `/verify?hash=0xb2224a8b49e40e1d4f5cde13a4314e29058ddfbd2a630ab1431fa2540fa9b951`, then the [explorer](https://sepolia.etherscan.io/tx/0xb2224a8b49e40e1d4f5cde13a4314e29058ddfbd2a630ab1431fa2540fa9b951) | Read live from the chain, and listed in our published evidence. |
| 2:25 | `/verify?hash=0x2dc8dca36b22a668eeb139bfb44d0335772a4f22f4d826977143ae13ad835785` | A real reclaim after a rejected deposit. |
| 2:40 | `/integrations` | CCTP ran both ways; the reverse run needed one manual step. LayerZero and Axelar proofs are from earlier harness runs, not this web app. No mainnet, no audit, real browser wallets not tested. |

All transaction hashes: [cctp-web.md](../../evidence/e01/testnet/cctp-web.md). What was tested:
[web-verification.md](../testing/web-verification.md).
