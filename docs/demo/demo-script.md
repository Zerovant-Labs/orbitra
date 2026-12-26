# Recording script: 90 seconds

**public testnet; unaudited; test assets only.** Say it at the start and at the end. Keep the site banner in frame.

Primary path is the recorded replay on `/judge`. It reads no settlement API and needs no wallet. A live lookup depends on two
free public hosts (Horizon and a Sepolia RPC) that keep limited history, so use it only as a labeled insert.

**Deployment state: no shot below has been shown on a deployed candidate.** NEW marks screens that exist only on
`integration/full-orbit`. MAIN marks screens already on `main`, still to be confirmed on the recorded deployment.

## Shots

Every page named is public. Do not open `/app`: it can show private workspace data.

| Time | State | Screen and click | Say |
|---|---|---|---|
| 0-6 s | MAIN, live read | `/verify?hash=0x7f8cae3246b5562038d6789443c438148198efac31d58c30e248e4dce040d227`. Show **Succeeded on chain.** | Public testnet, unaudited, test assets only. This deposit transaction succeeded. |
| 6-12 s | NEW, cut | `/judge`. **Replay recorded case**, **Recorded failure**. Show **Delivered 1.50 - Deposited 0 - Reclaimed 1.50 on Sepolia** and **RECORDED SNAPSHOT**. | Yet nothing was deposited. Should finance pay again? |
| 12-32 s | NEW | Under **Public transactions**, press **Next step** three times: Stellar burn, vault funded, attempt 1, attempt 2. | A recorded run from 24 December. USDC burned on Stellar reached the Sepolia vault. Both deposits were rejected, code 15. The cap is 1.00, so a retry cannot succeed. |
| 32-45 s | NEW | **Next step** once: **Reclaimed by the beneficiary**. Show the four answers with the beneficiary address. | The beneficiary took back 1.50 on Sepolia. It is not back on Stellar. Do not pay again. Review the invoice. No invoice is reduced automatically. |
| 45-62 s | NEW, calculation | **Same input, prevented**. Show **PREFLIGHT CALCULATION - no transaction** and **CAPACITY EXCEEDS**. | Same 1.50, same 1.00 cap. The new preflight stops this before the burn. This screen is the calculation, not a transaction. |
| 62-72 s | MAIN, SIMULATED | Scroll to **Simulated walkthrough**, **Guided flow**. Type `25001`, **Check policy**. Type `10000`, **Check policy**, **Approve as Approver A**, **Approve as Approver B**. Speed up or cut. | Simulation: policy refuses an amount over the cap, then two approvers approve a smaller one. |
| 72-80 s | NEW, cut | Back to the top. **Verified success**. **Next step** to **Deposit attempt 1: deposited**. | A different, recorded payment: 1.00 test USDC burned on Stellar and credited to the deposit contract. A scripted wallet signed. |
| 80-90 s | NEW, terminal | Run the offline consumer below. | The same evidence as JSON. One route: CCTP from Stellar testnet to Sepolia. Public testnet, unaudited, test assets only. |

```bash
node --experimental-strip-types examples/typescript/settlement.ts 4b79d7f91dd1eb18b3b10a351fb918367eed4052d22665c457f3984704920981 --offline
```

## Labels to burn into the video

- `RECORDED` on every replay shot. The capture date on screen is 25 December; the run was 24 December.
- `SIMULATED` from 62 s to 72 s. Its amounts are synthetic and are not the recorded payment.
- `CUT` at every jump and `SPEEDED UP` on any accelerated clicking.
- `ASSISTED: scripted test wallet signed` on the success shot. No browser wallet extension has been tested.

## Optional inserts, only if they work on the recording build

- Live receipt: `/judge`, **Check live hash**, **Check on the verify page**. Label `LIVE`. If it shows unavailable or
  incomplete, say so or cut. Never present the recorded case as the live result.
- Real preflight in the signed-in transfer form (**Signing blocked**, **Create intent** disabled). Needs a deployed API with the
  preflight and a signed-in testnet workspace bound to the 1.00 cap deposit contract. Not shown yet.

## Preflight checklist

- [ ] Write down the commit of the web (and API, if used) being recorded. Update the MAIN and NEW labels against it.
- [ ] Run the web in `TESTNET` mode. Open `/judge` and `/verify`; the banner reads `public testnet; unaudited; test assets only`.
- [ ] Load the 0 s `/verify` link just before recording. If it does not read **Succeeded on chain.**, open the same hash on
  [Sepolia Etherscan](https://sepolia.etherscan.io/tx/0x7f8cae3246b5562038d6789443c438148198efac31d58c30e248e4dce040d227) instead.
- [ ] Reload `/judge` before each take. This resets the case, the step and the simulation.
- [ ] Run the consumer command once from the repository root with Node 22.22.0. It must print `DO_NOT_PAY_AGAIN_REVIEW`.
- [ ] No signing, dispatch or wallet prompt during the recording. No private tab, notification or environment file on screen.
- [ ] Check the final length against the organizer rules. They have not been read directly.

## Longer walkthrough (about 3 minutes)

Public pages need no wallet; the app section needs a signed-in testnet workspace. Testnet only, not audited. The recorded version is
[Orbitra-Product-Demo.mp4](../assets/demo/Orbitra-Product-Demo.mp4) (machine voice, light theme).
The 26 December cut is [Orbitra-Full-Orbit-Demo.mp4](../assets/demo/Orbitra-Full-Orbit-Demo.mp4) (`2:46`, machine voice, dark theme).

Site: `http://localhost:3000` or your deployment of `main`. The public site must be redeployed before
`/judge` and `/verify` work there.

### Before you start

- Run the web in `TESTNET` mode, or `/demo` hides the web app transactions.
- Open two tabs: the Stellar dispatch and the Sepolia deposit below. Etherscan may ask for a human check.
- Do not start a live transfer on stage: Sepolia finality takes 13 to 20 minutes.

### Walkthrough

| Time | Click | Say |
|---|---|---|
| 0:00 | `/` | Policy-controlled treasury payments from Stellar Testnet to Ethereum Sepolia. Test tokens, not audited. |
| 0:15 | Scroll to **When a deposit fails** | The bridge can succeed and the deposit can still fail. The funds stay claimable. |
| 0:30 | `/judge`: type `25001`, **Check policy** | This flow is simulated. The policy refuses an amount over the cap. |
| 0:40 | Type `10000`, **Check policy**, **Approve as Approver A**, **Approve as Approver B** | Two approvers approve that exact payment. |
| 0:50 | **Run the deposit (capacity is full)**, **Reclaim to beneficiary** | The deposit fails and the beneficiary takes the funds back. |
| 1:00 | `/app` (signed in) | Balances per asset. What the app cannot confirm is flagged, not guessed. |
| 1:12 | `/app/policies`, scroll to **Limits and governance** | On-chain limits: 3 USDC per payment, 4 per day, listed recipient and approver. |
| 1:20 | `/app/approvals` | Approvals bind to the exact payment. In these runs a scripted test wallet signed. |
| 1:28 | `/app/transfers/7f4d62b8-b39b-4440-9d69-c1f32894a653`, scroll the timeline | Approval, hold, dispatch, delivery and deposit, each with its evidence hash. |
| 1:40 | `/app/transfers/496b986f-419d-4b17-bf2d-6eb9e90e64b6` | The deposit failed and the beneficiary reclaimed. |
| 1:50 | `/app/audit`, then `/app/ledger` | Audit history, and a ledger per asset. |
| 2:00 | `/judge`, **Recorded transactions** tab | Real testnet runs through the web app, signed by a scripted wallet. |
| 2:12 | Stellar tab: [dispatch](https://stellar.expert/explorer/testnet/tx/d468fe5fa5da2a665350b41d75d605b0fa50fa6f6c743e426c5d81300b17e4a9) | 1 USDC left the treasury contract. |
| 2:22 | `/verify?hash=0xb2224a8b49e40e1d4f5cde13a4314e29058ddfbd2a630ab1431fa2540fa9b951`, then the [explorer](https://sepolia.etherscan.io/tx/0xb2224a8b49e40e1d4f5cde13a4314e29058ddfbd2a630ab1431fa2540fa9b951) | Read live from the chain, and listed in our published evidence. |
| 2:35 | `/verify?hash=0x2dc8dca36b22a668eeb139bfb44d0335772a4f22f4d826977143ae13ad835785` | A real reclaim after a rejected deposit. |
| 2:45 | `/integrations` | CCTP ran both ways; the first reverse run needed one manual step, a later one did not. LayerZero and Axelar each completed once from a local web instance on 2026-12-25 and 2026-12-26. No mainnet, no audit, real browser wallets not tested. |

All transaction hashes: [cctp-web.md](../../evidence/e01/testnet/cctp-web.md). What was tested:
[web-verification.md](../testing/web-verification.md).
