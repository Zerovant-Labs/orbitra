# Journeys and access

The ordered steps below reference API operationId values, with exact paths in architecture/base-operations.yaml and architecture/additions.openapi.yaml. Each step inherits its interaction row, the associated transition in architecture/financial.md and the recovery rules below. J07 and later governance controls stay in Lab until gated.

## Authority

|Role|Effective rights and separation|
|---|---|
|Owner|Membership invitation, expiry and removal within own org. Cannot spend by ownership. Require a separately verified treasury role.|
|Treasury admin|Prepare policy, grant, pause and funding changes against actual contract admin membership. No implicit payment approval, finance review or beneficiary power.|
|Maker|Verify own session, propose supplier and invoice, request simulation, create and cancel unsubmitted own plans. Cannot verify own supplier, sign approval or accept own payment.|
|Approver|Read exact pending terms, approve or reject only assigned objects after independent address control. Distinct from proposer. No linked-file access by default.|
|Guardian|May pause a named route on a capable deployment. Never grant, pay, redirect, resume or export.|
|Operator|Observe, reconcile, investigate and prepare dispatch within assigned treasury. Signing requires actual operator key. Supplier review and finance acceptance each require explicit separate rights.|
|Beneficiary|Read own claim and minimized evidence. Only exact destination wallet can execute, retry, reclaim or withdraw. No general treasury access.|
|Delegate|Propose within one active mandate. Never issue grants, approve, change recipient, access invoices unrestrictedly or sign autonomous transfers.|
|Auditor|Read assigned redacted records and export only where expressly granted. No mutation or signing.|
|Public|View public evidence and Lab. Valid share token opens only its approved projection.|

API authorization intersects membership, scoped permission, current session, object tenant and actual chain role. No union across organizations. Require treasury assignment, deny by default. Owner/admin invitations expire at the recorded UTC deadline, single-use and revocable. Rotate session and CSRF on authentication, organization or wallet change. Reject account switch during signing. Analysts may inspect denials without executing. Require a different human for supplier verification, finance review and financial execution on a payment, including any associated aliases. Refuse finance review by a proposer, supplier owner, signer, supervisor acting as beneficiary, payment approver or delegate. Hold if independence is unknown. Unique operator identities must be validated by a human administrator.

## J01 · establish authority

1. Founder opens /app/onboarding, selects Stellar Testnet, accepts registerChallenge and signs SEP-10. registerVerify creates organization and owner session. Wrong origin, account or expired nonce returns no session.
2. Owner selects organization, creates two single-use invitations through createOrgInvitation. Each approver independently calls inviteChallenge and inviteAccept. Deny reused invite and foreign org reads. Verify three distinct eligible approvers including any separately assigned existing member before requiring 2 of 3.
3. Treasury admin opens /app/treasuries and initiates createTreasury. Check network, executable and constructor. Sign reviewed deployment only under separate operator release. Persist preparation and follow broadcastPreparation/getPreparation to finality. Resume by ID on reload.
4. Link accounts via linkAccountChallenge, wallet proof, verify and linkAccount. Separate SIWE Sepolia identity from Stellar signer. Fund via J06. Show balances only after closed-ledger evidence, trustline, minimum reserves and holds. Test T-020, V-GOV-10 and V-RISK-09.

## J02 · policy

1. Admin opens /app/policies/new. Enter Acme limits in financial.md with issuer, route, allowlist, validity and distinct approvers. createPolicy writes draft only.
2. simulate compares 25000 and 25001 plus 9000 with 22000 outstanding in synthetic fixtures. Display exact rule and actual enforcement. Unknown input disables activation. A route amount cap can be stricter than policy.
3. Diff old and new, inspect pending holds and beneficiaries. activate prepares signed policy change. Confirm installed version from event. Revalidate pending work, invalidate superseded signatures. Reject self-approval and late activation. Test V-GOV-09 and V-RISK-02.

## J03 · pay INV-1042

1. Maker uses createSupplier, revisePayee. A separate operator obtains payeeChallenge for exact network destination. Supplier signs the challenge only. verifyPayee binds method, reviewer, date and immutable version.
2. Maker uploads a scanned private document with uploadAttachment. createInvoice binds supplier, amount, asset, UTC due time and digest. Duplicate UI/CSV/API requests return existing matching object or conflict. No additional reservation.
3. On /app/transfers/new select invoice, verified payee and outbound USDC. quote returns fee units and deadline. createPlan/evaluatePlan freeze the leg. Lock allocation before consuming approval capacity. bindPlan creates a single intent. Distinguish allocation lock from the later on-chain reservation.
4. Two distinct approvers inspect all addresses, amount, fee, action, expiry and signer. approve signs the exact digest twice with different eligible keys. Reject stale payee, quote mismatch and reused signature. Reserve against current limits. Operator signs prepared source transaction after decoding and simulation. Persist transaction identity before handoff.
5. Observer records closed source debit, provider nonce and attestation, then finalized receiveCctp, Funded and exact token delta. Beneficiary separately signs execute with next attempt. Applied and matching reference credit establish verified principal. No automatic invoice credit.
6. Independent finance operator opens /app/invoices and invokes decideInvoice ACCEPT for the evidence-linked amount. Pending review blocks payment. Verify remaining balance, then CLOSE if fully paid and reconciled. Export from /app/ledger. Test V-B2B-01 through 05, V-B2B-15 and V-EVD-02.

## J04 · separate failed payment

1. Use another invoice and approved source payment, then verify actual fundedAt and net. Show eligible wallet and attempt count on /app/recovery.
2. Beneficiary executes the reference action. Exact capacity rejection preserves balance and immediately permits reclaim. A generic revert preserves the prior attempt and funding deadline. Test one second before and at +86400 against finalized block time.
3. Simulate a retry using next attempt only when useful. Simulate reclaim to the immutable beneficiary. Sign exactly one choice. Record transaction and observe terminal delta. Reject wrong wallet, repeated payout and unresolved competing transaction.
4. Show “Reclaimed to beneficiary” and “Action unexecuted”. Present independent review, never bridge reversal. Test V-SET-07, V-REL-03 and the F02 Foundry suite.

## J05 · interrupted submission

1. Disconnect immediately after handoff. Persist UNKNOWN and show “Checking the original transaction”. Disable resend, release and replacement.
2. Restart API, indexer and browser. Authenticate again. Reload by intent ID, compare persisted network, signer, nonce, hash, provider and event identity. No automatic wallet prompt.
3. Reconcile finalized success or proved failure once. Missing evidence opens assignIncident with next review time. Aged observations retain the hold and owner. Test V-REL-11/12 and V-RISK-16.

## J06 · directional rails

1. Admin reviews prepareFunding and signs single-use Stellar authorization. Verify exact funding digest and expiry. Sepolia owner separately signs bounded allowance and CCTP burn. Observe Circle message, typed forwarder destination and finalized Stellar delta. No outbound treasury budget.
2. Select ORBLZ or ORBAX for an authorized outbound test transfer. Observe GUID and OFT mint or ITS identity and token credit respectively. Reject wrong direction, token, action or recovery in both API and client.
3. Open route evidence, check current revision and authority. Fresh failure stays unavailable. Test V-SET-16 and F03–F05.

## J07 · three independent legs

1. Require B05 attribution, B06 vault, adapter and deployment gates. Otherwise open the labeled Lab. Review the 6000/3000/1000 example in financial.md.
2. Approvers bind order, amounts, fee caps and residual rule. Verify three isolated funded balances. Apply A and B. Reject C only. Display 8991 applied and 999 outstanding.
3. Reclaim C, verify no second execution of A/B, reconcile separate invoice decisions. Test V-SET-01 through 06 and V-REL-06.

## J08 · supplier change and evidence conflict

1. Maker changes destination, suspends old pending plans and requests proof for the new version. Deny stale approval and require a new quote and quorum. Already dispatched funds remain bound to the original address.
2. Submit two purported attestations for a conditional milestone in B07 Lab. Reject wrong issuer, duplicate operator and reused stable payment ID. Conflicting eligible evidence suspends acceptance.
3. Investigator documents resolution and immutable evidence. Independent reviewer reevaluates. Test V-EVD-04 through 07 and V-B2B-02.

## J09 · controlled delegate and pause

1. Admin grants scoped proposal rights. Compare allowed, excessive and concurrent final-unit proposals. Exactly one hold wins. Revoke before dispatch and confirm stale rejection.
2. Guardian pauses one route. Verify new exposure blocked there, unrelated permitted route available and existing claim serviceable. Show scope, actor and time.
3. Authorized admin records remediation and obtains fresh probe before resume. Reject guardian resume, payment or redirect. Test V-AGT-04/09 and V-GOV-04/05.

## J10 · independent evidence

1. Authorized auditor exports a server snapshot with ledger cutoff, count and digest. Compare all pages and fee assets on a clean host. Run both verifier modes in verification/runbook.md.
2. Mutate amount, payee, finality and build separately. Each must lose the relevant verification. An outage cannot prove a denial.
3. Operator records consent and creates an expiring projection. Viewer opens /verify/[receiptId]. Test expired access, revoked auditor, unauthorized file and missing token. No invoice identity or private link appears. Test V-EVD-01/13 and V-REL-18.

## All journeys

Back or reload discards unsigned transient wallet data and reloads the scoped server object. A double click reuses one idempotency key and disables the button until resolution. Before possible handoff a refusal leaves the draft available after fresh checks. After possible handoff use J05. Restore only opaque return path and operation ID across mobile deep links. Require fresh auth and independent status read on a second device. No cached authority or automatic signatures. Preserve terminal evidence on logout and clear local private state.
