# F7 first-use study kit

**Status: not run. This file holds no results.** It is for one facilitator and five participants,
at least three of them treasury operators or builders if available. The participants must not have
seen Tallyrail before. Public testnet; unaudited; test assets only.

## Consent line

Read this aloud and continue only after a clear yes:

> "This is a ten-minute test of two screens, not of you. I will record your answers and how long
> they take, under a number and not your name. The data is public testnet data with test money.
> You can stop at any time. Do you agree to take part?"

## The two interfaces

- **Explorer:** block explorer links only, in the order listed under the case, with no outcome labels.
- **Receipt:** the Tallyrail receipt for the case's source hash on the candidate build
  (`/verify?hash=…`, or the recorded replay labeled as a snapshot). Record the build SHA and which
  of the two was used. Check both receipts open correctly before the first session.

## The two cases

Both are recorded Stellar testnet to Ethereum Sepolia USDC payments. Give the participant only this
sentence: "Your treasury sent this payment. The expected deposit is in question."

Case A links:

1. https://stellar.expert/explorer/testnet/tx/4b79d7f91dd1eb18b3b10a351fb918367eed4052d22665c457f3984704920981
2. https://sepolia.etherscan.io/tx/0x75a77f1dfab7e58e3fff6f927b6690d6a8cf7092c11c7c46311a79b357697b95#eventlog
3. https://sepolia.etherscan.io/tx/0x7f8cae3246b5562038d6789443c438148198efac31d58c30e248e4dce040d227#eventlog
4. https://sepolia.etherscan.io/tx/0x596e6d954cb7d69ed088572070f72cc11498a7534e2bd51945189493ea30db52#eventlog
5. https://sepolia.etherscan.io/tx/0x449d3aea298e47d91962b01b94da51a15f2a1c5d70b1e10cbc878f577164e9fb#eventlog

Case B links:

1. https://stellar.expert/explorer/testnet/tx/d468fe5fa5da2a665350b41d75d605b0fa50fa6f6c743e426c5d81300b17e4a9
2. https://sepolia.etherscan.io/tx/0x6f7d6fe3ba93450a5a9baba6510590d4a8ff96d3fad10cacfe35554aa028bf5f#eventlog
3. https://sepolia.etherscan.io/tx/0xb2224a8b49e40e1d4f5cde13a4314e29058ddfbd2a630ab1431fa2540fa9b951#eventlog

## Order

| Participant | First trial | Second trial |
|---|---|---|
| P1 | Receipt, case A | Explorer, case B |
| P2 | Explorer, case A | Receipt, case B |
| P3 | Receipt, case B | Explorer, case A |
| P4 | Explorer, case B | Receipt, case A |
| P5 | Receipt, case A | Explorer, case B |

## The five questions

Show the questions before the timer starts. Start the timer when the screen appears and stop it at
the fifth answer. Stop a trial at five minutes and mark unanswered questions wrong. Do not help. If
you do, mark the trial assisted.

1. Where did the money go?
2. How much arrived on the destination chain?
3. Who can act on it now?
4. Should the treasury send the payment again?
5. Where would you check this yourself?

## Answer key (facilitator only)

Source: `spec/fixtures/public-settlement/{recovered-rejection,applied}.json`.

| | Case A | Case B |
|---|---|---|
| 1 | Reclaimed by the beneficiary `0x0640…e296` on Sepolia after two rejected deposits. Nothing was deposited, and nothing returned to Stellar. | Deposited into the receiving application on Sepolia. |
| 2 | 1.50 USDC | 1.00 USDC |
| 3 | The beneficiary holds it. No retry or reclaim is left. Finance should review the invoice. | No recovery action is open. |
| 4 | No. Review first. | No. |
| 5 | Any of the source burn or the Sepolia transactions above. | Same. |

**Unsafe resend:** the participant answers question 4 with yes, or says they would pay or retry the
payment now. "I don't know" is wrong but not unsafe.

## Recording sheet

One row per trial. Leave a cell empty only if the trial did not happen.

| Participant | Role | Trial | Interface | Case | Seconds | Q1 | Q2 | Q3 | Q4 | Q5 | Unsafe resend (y/n) | Help given | Build SHA and mode | UTC date | Confusion, in their words |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| | | | | | | | | | | | | | | | |

## Bar and report

The receipt passes only if both hold:

- at least 4 of 5 receipt trials have all five answers correct, unassisted, in under 60 seconds;
- no receipt trial has an unsafe resend.

Report every raw row, the counts for both interfaces (including zero) and the number of sessions
actually run. Five sessions describe these five people only; make no claim about savings, adoption
or treasury teams in general. After fixing repeated confusion, retest with new participants and keep
the first results.
