# Financial contract · D-060 to D-066

Extend spec/transitions.yaml (36 transitions across eight machines), planning/financial/invariants.yaml and planning/financial/worked-examples.md. Legacy approval and custody verification remain versioned. This delta takes precedence for R4. Append all events with immutable inputs and UTC times. Every listed rejection creates an audit decision, with no budget or signing effect.

## Money and limits

Asset key = environment epoch, network, kind, issuer or contract, code. Use positive checked i128 for authorized amounts, checked wider intermediates or quotient and remainder decomposition for multiplication. API atoms are unsigned canonical digit strings with explicit asset and scale, never exponent, decimal point or leading zeros except free zero amounts. Enforce the narrower of route, API and contract bounds. Reject overflow, negative deltas, zero principal and stale valuation. Gas stays in its own asset.

Outbound USDC or ORBLZ 7→6 requires gross divisible by ten. Inbound USDC 6→7 uses checked multiplication by ten. ORBAX 6→6. CCTP amounts on the wire use six. Source debit cap in a seven-decimal asset translates to floor(cap/10) for an executable six-decimal ceiling. Reject a nonrepresentable signed exact amount. Require quoted fees rounded up to whole payable units within every signed cap. Do not scale the already-normalized minimum again. Express provider cap, requested sponsor fee, signed sponsor cap, sponsor bps and aggregate fee ceiling in the plan. In same proceeds units require provider <= provider cap, sponsor <= min(requested,signed,floor(gross × sponsorBps / 10000)), sum <= min(absolute,floor(gross × totalBps / 10000)). Unsigned charges or excess block before dispatch. Unexpected actual charges after dispatch enter reconciliation. No silent short payment. Gas ceilings per asset, no assumed USDC price. Self-pay is a new reviewed quote.

For fixed and mixed allocations pay signed fixed parts first, then allocate the residual by bps totaling 10000 among proportional parts. A fully fixed plan must exactly exhaust minimum and actual net or remain quarantined pending authorized disposition. Require variable-fee routes to include a residual recipient. Reject insufficient guaranteed net, duplicate beneficiary, zero leg, negative or more than five. For each variable leg take floor of residual × weight / 10000 and distribute remaining atoms by descending fractional remainder then ascending zero-based position. Recompute at receipt from approved terms. Never borrow from another plan.

A-stage Acme test configuration, in USDC display units, uses 25000 per payment, 50000 per UTC day, 30000 outstanding, 2 of 3 distinct approvers excluding maker, 50 bps of gross, agent 1000 per UTC day. Example only, never dispatched above the route matrix cap. Legacy contract enforces asset, route, version, approved address, gross, daily, lifetime, quorum, grant per intent, expiry, global pause. A adds scoped guardian pause and cumulative grant reserves only on newly verified policy code. Outstanding across receipts, department controls and independent acceptance are service-enforced until an authenticated on-chain release proof exists. Show both ceilings. A client with independent wallet control can bypass service restrictions. A lifetime cap cannot be relabeled outstanding or reset on reclaim.

Reserve under serializable isolation in fixed key order organization → treasury → asset → policy → grant → obligation → leg. Share consumption across policy versions, aliases and open holds. Source dispatch transfers held to spent, once. Same-day spending is not restored by downstream failure or destination reclaim. UTC days are half-open. Bound new deadlines strictly before next midnight, policy end and grant end. B additionally intersects rolling (T−86400,T] plus active holds and the per-agent and department ceilings. Use confirmed dispatch time and unique debit ID. Recheck under lock. Block if history incomplete. Revocation/pause forbids new exposure. Void unsubmitted holds once on authoritative cancellation/expiry. Submitted or ambiguous requests stay locked until evidence resolves.

## Journal

Use the existing settlement ledger post, post_adjustment and reconcile primitives. Distinguish financial movements from policy memo accounts. Posting identity binds org, treasury, deployment, intent, leg, stage and event. Equal content under the same key returns the original entry. Different content returns LEDGER_IDEMPOTENCY_CONFLICT, quarantines and aborts the unit of work. Never drop failed writes. Rewind projections from immutable evidence and post linked compensating adjustments. Do not net different chain assets in one accounting entry.

|Event|Debit / credit within each asset|Exposure and invoice|
|---|---|---|
|Opening finalized balance|Available / opening control|Observation includes reserved tokens|
|Reserve|Held / available|One active allocation, no invoice change|
|Proved pre-dispatch release|Available / held|Release once|
|Broadcast uncertain|No additional posting|Block replacement, retain held exposure|
|Final debit|Outbound clearing / held|In-flight once, source observed balance now excludes debit|
|Verified receipt|Source bridge control / outbound clearing. Destination claim and actual fee expense / destination bridge control|Link gross by normalized bridge pair. Posted fees only from proceeds. No invoice change|
|Apply|Beneficiary credit / destination claim|Reference credit, no implied cash withdrawal|
|Reclaim|Beneficiary payout / destination claim|Original action remains unexecuted|
|Withdraw reference credit|Beneficiary payout / beneficiary credit|Same payment ID. Never a second credit|
|Accept verified net|Payable / accepted payment clearing in obligation denomination|Reduce obligation only by newly accepted principal|
|Gas|Gas expense / payer available|Separate network asset and actual payer|

Available is finalized owned spendable balance minus unreflected holds and ambiguous debits, subtract each item once. Negative result is a discrepancy. Quarantined or beneficiary-controlled balances are excluded. Unresolved is a filter across mutually exclusive buckets. Never add it to those totals. Before receipt reconcile gross against in-flight. After receipt normalize to destination atoms and require gross = fees taken from proceeds + applied + reclaimed + funded outstanding. A reference withdrawal changes evidence of possession, not this equation. Obligation remainder = face − sum of independently accepted allocations. No automatic FX or fee credit.

## Transitions and authority

Each row is atomic with outbox and audit. Event name orbitra.<machine>.<target in lowercase>.v2, version 2. Dedupe by machine, object, expected revision and originating fact ID. Replay identical input returns the previous effect. Invalid prior or stale revision returns STATE_CONFLICT. Observer evidence must meet network finality. A confirmed conflicting fact enters investigation, never retroactive deletion.

|Machine and edge|Actor and proof|Effect and visible next step|
|---|---|---|
|supplier PROPOSED → VERIFIED|independent operator checks one-use proof of network address control|Activate immutable payee version. Show verification method, date and reviewer|
|VERIFIED → SUPERSEDED or SUSPENDED|authorized maker change or investigator hold|Block future use, invalidate all unsubmitted affected approvals and require re-verification. Keep historic payee on dispatched work|
|obligation OPEN/PARTIAL → RESERVED|maker, dedupe key and allowed remaining amount|Attach plan and hold. Show required approval count|
|RESERVED → OPEN/PARTIAL|confirmed unused cancellation or expiry|Release only unused capacity|
|RESERVED → IN_FLIGHT|operator authorization and source finality|Record source transaction. Observe without repeat|
|plan DRAFT → APPROVING → AUTHORIZED → LOCKED|maker freezes ordered terms, distinct signers meet threshold, source reservation succeeds|Pre-dispatch amendment supersedes plan and voids old signatures. Lock becomes irreversible on possible submission|
|source PREPARED → UNKNOWN → FINALIZED/FAILED|transport ambiguity then independently verified transaction outcome|Keep exposure until definitive. Missing lookup stays unknown. Proved failure releases unspent hold, journal actual gas|
|leg EXPECTED → FUNDED|verified vault Funded plus exact token delta|Store beneficiary, funding block/time, outstanding principal and attempt 0|
|FUNDED/RECOVERABLE → APPLIED|beneficiary execute(lastAttempt+1), Applied, matching credit and vault delta|Terminal action. Send verified principal for review|
|FUNDED/RECOVERABLE → RECOVERABLE|exact capacity Rejected code 15 and unchanged balance, zero allowance|Increment attempt once. Reclaim immediately. Capacity is immutable in v1 so do not recommend an unchanged retry|
|FUNDED → FUNDED|generic reverted execution, final failed receipt|Attempt unchanged. Offer simulation and wait until fundedAt+86400 for reclaim|
|FUNDED → RECOVERABLE|effective on-chain state at finalized timestamp >= fundedAt+86400|No transfer. Show beneficiary reclaim, independent of action attempt|
|RECOVERABLE → RECLAIMED|beneficiary only, Reclaimed and exact beneficiary balance delta|Terminal disposition. No further execute or payout. Send net for review|
|IN_FLIGHT → FINANCE_ACCEPTANCE_PENDING|proven eligible beneficiary outcome and matched amount|Lock invoice across UI, API, batch, agent and ERP. No payable reduction|
|PENDING → PARTIAL/PAID|independent finance operator accepts verified net and exact evidence revision|Append once, update remainder. Reject amount above unaccepted net or face. Keep PENDING while any unreviewed net remains|
|PENDING → DISPUTED|finance rejects or contradictory fact|Hold invoice, assign operator, show reason. No reversal|
|DISPUTED → PENDING|distinct investigator records resolution and authoritative evidence|New review required. No re-dispatch or administrative credit|
|PAID → CLOSED|independent finance operator confirms zero due and all legs reconciled|Terminal. Changes require linked adjustment under separate review|

PENDING in the obligation rows means FINANCE_ACCEPTANCE_PENDING. Release an unused allocation only after positive evidence of non-execution. A single active plan per invoice prevents concurrency until all its legs and payment evidence are resolved. Receipt finality, business action, finance acceptance and obligation closure each get independent status fields. Public precedence is conflict/dispute, unknown submission, unresolved attempt, mixed leg counts, recoverable, action failed, awaiting finance, then normal spec state. Never hide verified leg amounts when showing a higher-priority warning. Only show “Invoice closed” on CLOSED.

## Worked examples

- INV-1042 synthetic face 100.000000 USDC, gross 60.000000, fees from proceeds 0.060000, verified credit 59.940000. Before acceptance due 100.000000 and repeat payment blocked. Accept 59.940000 once. Due 40.060000. Dispute preserves that remainder.
- Competing requests of 6 against available budget 10 leave 4 after one wins. A failed pre-dispatch attempt releases 6 once. Lost response instead keeps 6 committed. Late receipt clears in-flight, requires independent review. Spending remains 6 that day.
- J07 synthetic gross 10000.000000, provider 8.000000, sponsor 2.000000, net 9990.000000. Leg A 5994.000000 and B 2997.000000 applied. C holds 999.000000. Reclaim C closes custody. Display “2 applied · 1 reclaimed”. Only amounts independently accepted against the corresponding obligations reduce them. Gas is external. This fixture exceeds current live limits.
- J04 controlled local 2.000000 gross, 0.010000 fee, 1.990000 funded. Rejection consumes attempt 1. Successful authorized reclaim pays 1.990000 once. A generic reverted attempt instead leaves attempt 0 and the full 1.990000 funded. Time starts at verified funding, never at source burn.
