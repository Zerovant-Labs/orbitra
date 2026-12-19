# Orbitra
Eyebrow — Cross-chain treasury infrastructure
One treasury. Multiple chains. Verify every outcome. (only “Verify every outcome.” carries the gradient)

| Route | Heading | Lead | Actions |
|---|---|---|---|
| / | One treasury. Multiple chains. Verify every outcome. | Set your spending limits once. Orbitra moves funds between Stellar and Ethereum Sepolia, then confirms what happened on the other side. | Launch testnet app, Explore the docs |
| /product | One treasury. Multiple chains. | See balances, approve proposals and reconcile each outcome. | See the workflow |
| /how-it-works | Follow a transfer | A signature starts a process. Final records show where it ended. | View testnet evidence |
| /integrations | Supported routes | Check the asset, direction and evidence before you send. | Filter network, Inspect proof |
| /security | Who can move funds? | Wallet owners sign. Contracts check treasury permissions. Recovery depends on the route. | Read the trust model |
| /developers | Build with Orbitra | Request a quote, prepare a transfer and inspect its receipt with the SDK. | Open API reference |
| /demo | Inspect a testnet settlement | Follow a recorded transaction from approval through final receipt. | View release evidence |
| /status | Service status | Each result includes its last observation. Unknown means we lack recent evidence. | Refresh |
| /docs | Orbitra documentation | Learn how authorization, delivery and recovery work on testnet. | Start building |
| /about | About Orbitra | Zerovant Labs built Orbitra for Stellar Hacks Full Orbit. The project is independent. | Explore the product |
| /privacy | Prototype privacy | We process wallet addresses and transaction references to reconcile testnet activity. | Review security |
| /terms | Testnet terms | Use test tokens only. Transfers may be irreversible. This prototype has no independent audit. | Read limitations |
| /404 | Page unavailable | Check the address or return to Orbitra. | Return home |
| /app | Treasury overview | Review available funds, commitments and exceptions by asset. | Get started, New transfer |
| /app/onboarding | Set up your treasury | Connect a testnet wallet and verify its permissions. | Connect wallet, Verify wallet, Create treasury, Link account, Set policy |
| /app/treasuries | Treasuries | Select one treasury to view its accounts and policies. | Switch treasury, Create treasury |
| /app/accounts | Accounts | Check account control and the age of each balance. | Link account, Unlink account |
| /app/policies | Spending policies | Review version history before changing a spending limit. | New policy, Simulate, Activate, Revoke |
| /app/policies/new | New policy | Choose one asset and set limits in its native units. | Save draft, Review policy |
| /app/agents | Agent proposals | Agents can propose transfers. A human must approve them. | Grant proposal access, Generate proposal, Revoke access, Review transfer |
| /app/transfers | Transfers | Find an intent by ID or filter by status. | Find transfer, Next page, New transfer |
| /app/transfers/new | New transfer | Check the route, beneficiary, fee ceiling and minimum receipt. | Get quote, Create intent, Check policy |
| /app/transfers/[intentId] | Transfer details | Follow source finality, receipt and destination action separately. | Prepare transaction, Submit reference, Cancel intent, View recovery |
| /app/approvals | Approvals | Confirm the exact effect and expiry of each request. | Approve, Reject |
| /app/recovery | Recovery | Only a funded claim can be reclaimed. The original bridge transfer stays final. | Retry deposit, Reclaim funds |
| /app/ledger | Reconciliation | Compare actual movements and fees in each asset. | Download report |
| /app/audit | Audit history | Inspect who authorized each change and which evidence supports it. | Download audit |
| /app/settings | Settings | Review session security and treasury controls. | Change theme, Pause transfers, Resume transfers, Sign out |
## Homepage copy (apps/web/app/page.tsx is the source)
Page title — One treasury. Multiple chains. Verify every outcome. | Orbitra.
Environment notice, top of “/” only — testnet mode: Testnet deployment · Live testnet proof · CCTP V2 · OFT V2 · Axelar ITS · View proof records. Fixture mode: Local fixture mode · No published testnet proof yet. Treasury operations are unavailable until testnet gates close. · View fixture walkthrough.
Hero notes — Policy-enforced · Evidence-driven · Bounded recovery. Figures — 3 Independent settlement rails · 4 Directed testnet routes · 2 Networks · Stellar & Sepolia · 24h Delay before eligible vault reclaim.

## Homepage sections in order
1. Designed for treasury operations. A transfer can arrive before the job is done. Funds landing is only half of a transfer. Orbitra tracks each asset, waits for proof of delivery and tells you clearly what you can still do if something fails. Cards: Policy at the source / Independent rails / Recoverable settlement.
2. From intent to verified outcome. Each step leaves a receipt, and arriving is never counted as finished. Steps: Define policy / Approve digest / Observe delivery / Verify outcome.
3. Human-defined policy. Agents propose. Authorized people decide.
4. Three routes, different assets. Four one-way routes. Each states which asset moves and whom you are trusting.
5. When a deposit fails. The bridge can succeed and the deposit can still fail. On supported routes, Orbitra keeps the funds set aside for the rightful recipient until they are retried or reclaimed.
6. For finance teams, fintechs and developers. Cards: Treasury admin / Finance operator / Auditor.
7. Inspect the evidence. Testnet mode: Recorded testnet transactions with explorer links. Fixture mode: No published testnet proof yet. Fixture walkthroughs are not live evidence.
8. Build with Orbitra. Start with the versioned SDK. Testnet assets only, and not yet independently audited. Developer portal · Launch testnet app.

## Preloader copy
Layer 0 · Layer 1 · Layer 2. Orbitra settles between Stellar Testnet and Ethereum Sepolia. Dimmed chains are not supported. Counter messages — Ready / Slow network. Still loading the page / You are offline. Waiting for the network.

## Shared text
Confirm dialog — Review this transaction. Verify the network, signer, asset, amount, beneficiary, maximum fees and expiry. A confirmed transfer may be irreversible. Buttons — Sign in wallet / Go back. Reclaim dialog — Send the full claim to the displayed beneficiary? Reclaim on destination / Cancel. Pause dialog — Pause new transfers? Existing claims remain accessible. Pause transfers / Keep active.
Toasts — Copied. / Request recorded. Waiting for chain evidence. / Wallet disconnected. / Report downloaded. / Preferences saved.
Capability badges — Unverified / Documented / Live testnet proof / Unsupported. Recorded evidence is labeled Recorded testnet walkthrough. Use errors.yaml verbatim for server failures.

| State | Display |
|---|---|
| loading | Loading the latest records… |
| empty | No records yet. |
| error | We could not load these records. Try again. |
| stale | Last observation is stale. Refresh before signing. |
| partial | Some evidence is still missing. |
| forbidden | Your role cannot perform this action. |
| disconnected | Connect your wallet to continue. |
| network | Switch to the displayed test network. |
| unknown | Submission unresolved. Do not send again. |
| rejected | Signature declined. No confirmation received. |
| expired | Quote expired. Get a new quote. |

| Timeline | Label |
|---|---|
| DRAFT | Policy drafted |
| DENIED | Policy denied |
| AWAITING_APPROVAL | Approval required |
| AUTHORIZED | Approved |
| RESERVED | Budget reserved |
| PREPARED | Ready to sign |
| SUBMISSION_UNKNOWN | Check submission before retrying |
| SUBMITTED | Submitted |
| FAILED_SOURCE | Source failed |
| FINALIZED | Source confirmed |
| PENDING | Waiting for delivery |
| DELAYED | Delivery delayed |
| DELIVERED | Provider delivered |
| RECEIVED | Funds received |
| ACTION_PENDING | Deposit pending |
| ACTION_FAILED | Deposit failed |
| RECOVERABLE | Retry or reclaim |
| RETRY_PENDING | Retry requested |
| COMPLETED | Deposit confirmed |
| RECLAIMED | Reclaimed on destination |
| RECONCILIATION_REQUIRED | Reconciliation required |
| CANCELLED | Cancelled before dispatch |
| EXPIRED | Policy expired |

## Detail and confirmation text
- Policy simulation — This preview uses the displayed balances and limits. The treasury checks them again at dispatch.
- Grant proposal access — This agent may suggest transfers within the displayed limits. Only authorized people can approve or sign.
- Revoke proposal access — Stop new proposals and invalidate unspent authority. Already sent transfers remain visible.
- Approve transfer — Check the policy version and complete payment details. Approval applies to this intent only.
- Reject transfer — Decline this request and invalidate any unused authorization.
- Cancel request — Wait for confirmation before using this budget again.
- Link account — Prove control of this address. We never ask for a recovery phrase.
- Unlink account — Only empty accounts with no unresolved activity can be unlinked.
- Submission unknown — Check the original hash and account activity. Do not sign a replacement.
- Deposit failed — The reference application rejected this deposit. Check the claim amount and beneficiary before continuing.
- Delivery delayed — The source transfer is confirmed. Destination evidence has not arrived.
- Reclaim confirmed — The displayed amount was paid to the destination beneficiary. The original transfer remains final.
- Empty approvals — No requests need your approval.
- Empty claims — No eligible claims are available.
- Empty ledger — No confirmed movements for this asset.
- Empty agents — Grant proposal access to start a manual review.
- Empty transfer list — No transfers match these filters.
- Export — Download a private report for this treasury. Store it securely.
- Network mismatch — Switch to the network shown above and reconnect your wallet.

## Prototype privacy copy for owner review
Orbitra uses connected wallet addresses, account permissions and transaction references to show testnet activity. Your wallet keeps your signing credentials. Public network activity may remain visible after you disconnect. We retain operational logs for seven days and encrypted backups for 30 days. We retain reconciliation evidence for 90 days after the event, with longer retention for unresolved claims or required preservation. Only approved demonstration records are published. We use a required session cookie and no advertising trackers. Contact Zerovant Labs using the verified support link to request access or deletion.

## Testnet terms copy for owner review
Use dedicated test accounts and test assets only. Test tokens have no financial value. Networks can reset and external providers can delay or reject transfers. Inspect every transaction before signing. A source transfer may be irreversible. Recovery is limited to eligible balances received by the supported vault. This prototype has not been independently audited. Never submit private keys, seed phrases or sensitive information. Stop using the app if the displayed network or recipient is incorrect.

## Origin and contact
Publish verified owner contact and disclosure links only after approval. Omit unconfirmed contributors, domains, logos and proof. Until verification, show the applicable testnet capability badge and “No published testnet proof yet.”
