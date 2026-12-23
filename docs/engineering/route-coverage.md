# /app route coverage (FIX-09)

UI control, SDK or client call, endpoint and handler for each `/app` route, at source `88cbf06`.

## Result

- One endpoint has no handler: `GET /api/v1/treasuries/{id}/incidents` (page load of `/app/incidents`, `apps/web/src/incidents.ts:26`). `spec/openapi.yaml` marks it `x-served: false`. The page reports incident status as unknown and has no write control.
- Every other call found by the scan has a registered handler.
- `/app/settlement` has no plan list: the service has no list endpoint. A plan opens by id.

## How to read this

- This is a static source scan. No request was sent, and permissions, feature flags and response behaviour were not checked. "Registered" does not mean "works".
- Paths are relative to `apps/web/` (UI) or the repository root (handlers). `At` is the control; `Call site` is the line that calls.
- One control can list several endpoints: a shared handler branches (for example approve, prepare, retry, reclaim), and a few actions re-read state afterwards.
- `(page load)`, `(page code)` and `(inline handler)` mean the scan could not name a button label. Some labels are the nearest form field or action title.
- `/app`, `/app/transfers`, `/app/ledger` and `/app/audit` render the workspace loaded by `useTreasury` (last table). Their filters and exports run in the browser.

Two calls use `fetch` directly and were checked by hand:

| Call | At | Endpoint | Handler |
|---|---|---|---|
| `invoiceService.upload` | src/client.ts:4857 | `POST /api/v1/treasuries/{id}/attachments` | crates/api/src/main.rs:2659 |
| `verifyPublicShare` (`/app/audit`, src/ui/views/audit.tsx:153) | src/client.ts:5375 | `POST /api/v1/public/receipts/{id}/verify` | crates/api/src/main.rs:2677 |

## `/app/accounts`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| handleLinkAccount | ui/views/accounts.tsx:391 | `linkAccountAddressAsync` | ui/views/accounts.tsx:201 | `POST /api/v1/treasuries/{id}/accounts` | `link_account` crates/api/src/main.rs:2570 |
| handleLinkAccount | ui/views/accounts.tsx:391 | `linkAccountAddressAsync` | ui/views/accounts.tsx:201 | `POST /api/v1/treasuries/{id}/accounts/challenge` | `link_account_challenge` crates/api/src/main.rs:2574 |
| Unlink account | ui/views/accounts.tsx:287 | `unlinkAccountAddress` | ui/views/accounts.tsx:233 | `DELETE /api/v1/treasuries/{id}/accounts/{id}` | `unlink_account` crates/api/src/main.rs:2578 |
| (page load) | ui/views/environment-values.ts:29 | `requestJson` | ui/views/environment-values.ts:29 | `GET /api/v1/assets` | `assets` crates/api/src/main.rs:2527 |

## `/app/agent-tools`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page load) | ui/views/c03.tsx:12 | `listAgentToolProposals` | ui/views/c03.tsx:12 | `GET /api/v1/treasuries/{id}/agent-tool-proposals` | `list_proposals` crates/api/src/c03.rs:28 |
| Full asset id | ui/views/c03.tsx:9 | `callAgentTool` | ui/views/c03.tsx:18 | `POST /api/v1/treasuries/{id}/agent-tools/{id}` | `call` crates/api/src/c03.rs:27 |

## `/app/agents`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| Revoke | ui/views/agents.tsx:118 | `revokeDelegation` | ui/views/agents.tsx:118 | `POST /api/v1/treasuries/{id}/delegations/{id}/revoke` | `revoke_delegation` crates/api/src/main.rs:2610 |
| Revoke access | ui/views/agents.tsx:159 | `revokeDelegation` | ui/views/agents.tsx:159 | `POST /api/v1/treasuries/{id}/delegations/{id}/revoke` | `revoke_delegation` crates/api/src/main.rs:2610 |
| (inline handler) | ui/views/agents.tsx:201 | `generateAgentProposal` | ui/views/agents.tsx:204 | `POST /api/v1/treasuries/{id}/agent-proposals` | `propose_plan` crates/api/src/main.rs:2706 |
| (page code) | ui/views/agents.tsx:260 | `grantDelegation` | ui/views/agents.tsx:260 | `POST /api/v1/treasuries/{id}/delegations` | `create_delegation` crates/api/src/main.rs:2606 |
| (page load) | ui/views/environment-values.ts:29 | `requestJson` | ui/views/environment-values.ts:29 | `GET /api/v1/assets` | `assets` crates/api/src/main.rs:2527 |

## `/app/approvals`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/approvals` | `approve_intent` crates/api/src/main.rs:2688 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/retry` | `retry_intent` crates/api/src/main.rs:2698 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/reclaim` | `reclaim_intent` crates/api/src/main.rs:2699 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/prepare` | `prepare_intent` crates/api/src/main.rs:2689 |
| Cancel intent | ui/views/approvals.tsx:184 | `cancelTransferIntent` | ui/views/approvals.tsx:78 | `POST /api/v1/intents/{id}/cancel` | `cancel_intent` crates/api/src/main.rs:2695 |
| (page load) | ui/views/approvals.tsx:265 | `useSupplierDirectory` | ui/views/approvals.tsx:265 | `GET /api/v1/treasuries/{id}/suppliers` | `suppliers_list` crates/api/src/main.rs:2614 |
| (page load) | ui/views/approvals.tsx:265 | `useSupplierDirectory` | ui/views/approvals.tsx:265 | `GET /api/v1/treasuries/{id}/invoices` | `invoices_list` crates/api/src/main.rs:2618 |
| (page load) | ui/views/approvals.tsx:265 | `useSupplierDirectory` | ui/views/approvals.tsx:265 | `GET /api/v1/treasuries/{id}/suppliers/{id}/payees` | `payees_list` crates/api/src/main.rs:2630 |
| Dispute / Accept | ui/views/approvals.tsx:339 | `invoiceService.decide` | ui/views/approvals.tsx:292 | `POST /api/v1/treasuries/{id}/invoices/{id}/decisions` | `invoice_decide` crates/api/src/main.rs:2626 |

## `/app/audit`

No service call found by this scan.


## `/app/enterprise`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page load) | ui/views/c04.tsx:15 | `useSupplierDirectory` | ui/views/c04.tsx:15 | `GET /api/v1/treasuries/{id}/suppliers` | `suppliers_list` crates/api/src/main.rs:2614 |
| (page load) | ui/views/c04.tsx:15 | `useSupplierDirectory` | ui/views/c04.tsx:15 | `GET /api/v1/treasuries/{id}/invoices` | `invoices_list` crates/api/src/main.rs:2618 |
| (page load) | ui/views/c04.tsx:15 | `useSupplierDirectory` | ui/views/c04.tsx:15 | `GET /api/v1/treasuries/{id}/suppliers/{id}/payees` | `payees_list` crates/api/src/main.rs:2630 |

## `/app/evidence`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page code) | ui/views/b07.tsx:66 | `downloadEvidenceDocument` | ui/views/b07.tsx:66 | `GET /api/v1/treasuries/{id}/evidence/{id}/document` | `download_document` crates/api/src/b07.rs:2753 |
| Salted fields | ui/views/b07.tsx:136 | `submitEvidence` | ui/views/b07.tsx:139 | `POST /api/v1/treasuries/{id}/evidence` | `submit_evidence` crates/api/src/b07.rs:2745 |
| Signed at | ui/views/b07.tsx:146 | `attestEvidence` | ui/views/b07.tsx:147 | `POST /api/v1/treasuries/{id}/evidence/{id}/attestations` | `attest` crates/api/src/b07.rs:2746 |
| Review action | ui/views/b07.tsx:154 | `reviewEvidence` | ui/views/b07.tsx:155 | `POST /api/v1/treasuries/{id}/evidence/{id}/reviews` | `review_evidence` crates/api/src/b07.rs:2747 |
| Evidence digest | ui/views/b07.tsx:162 | `consumeEvidencePayment` | ui/views/b07.tsx:163 | `POST /api/v1/treasuries/{id}/evidence/{id}/payment` | `consume_payment` crates/api/src/b07.rs:2748 |
| Invoice id | ui/views/b07.tsx:170 | `acceptInvoiceEvidence` | ui/views/b07.tsx:171 | `POST /api/v1/treasuries/{id}/invoices/{id}/evidence-acceptance` | `accept_for_invoice` crates/api/src/b07.rs:2757 |
| Field mapping | ui/views/b07.tsx:209 | `createEvidenceSource` | ui/views/b07.tsx:211 | `POST /api/v1/treasuries/{id}/evidence/sources` | `create_source` crates/api/src/b07.rs:2735 |
| Public key (0x and 64 hex) | ui/views/b07.tsx:217 | `createEvidenceKey` | ui/views/b07.tsx:218 | `POST /api/v1/treasuries/{id}/evidence/sources/{id}/keys` | `create_key` crates/api/src/b07.rs:2739 |
| Effective at | ui/views/b07.tsx:225 | `revokeEvidenceKey` | ui/views/b07.tsx:226 | `POST /api/v1/treasuries/{id}/evidence/sources/{id}/keys/{id}/revoke` | `revoke_key` crates/api/src/b07.rs:2740 |
| Independent operators required (2 to 10) | ui/views/b07.tsx:235 | `publishEvidenceRule` | ui/views/b07.tsx:237 | `POST /api/v1/treasuries/{id}/evidence/rules` | `publish_rule` crates/api/src/b07.rs:2744 |
| Expires at | ui/views/b07.tsx:266 | `createEvidenceGrant` | ui/views/b07.tsx:268 | `POST /api/v1/treasuries/{id}/evidence/grants` | `create_grant` crates/api/src/b07.rs:2761 |
| Grant id | ui/views/b07.tsx:275 | `revokeEvidenceGrant` | ui/views/b07.tsx:276 | `POST /api/v1/treasuries/{id}/evidence/grants/{id}/revoke` | `revoke_grant` crates/api/src/b07.rs:2762 |

## `/app/exposure`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page code) | ui/views/c02.tsx:12 | `getExposure` | ui/views/c02.tsx:12 | `GET /api/v1/treasuries/{id}/exposure` | `exposure` crates/api/src/c02.rs:27 |
| Observed at (Unix seconds) | ui/views/c02.tsx:79 | `approveValuation` | ui/views/c02.tsx:81 | `POST /api/v1/treasuries/{id}/valuations` | `approve` crates/api/src/c02.rs:26 |

## `/app/forecasts`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| Record today's forecast | ui/views/c06.tsx:44 | `createForecast` | ui/views/c06.tsx:48 | `POST /api/v1/treasuries/{id}/forecasts` | `create` crates/api/src/c06.rs:25 |
| Read backtest | ui/views/c06.tsx:62 | `getForecasts` | ui/views/c06.tsx:66 | `GET /api/v1/treasuries/{id}/forecasts` | `backtest` crates/api/src/c06.rs:25 |

## `/app/funding`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| Consents to cover another contributor's shortfall | ui/views/c05.tsx:32 | `createFundingMandate` | ui/views/c05.tsx:34 | `POST /api/v1/treasuries/{id}/funding-mandates` | `mandate` crates/api/src/c05.rs:26 |
| Revoke mandate | ui/views/c05.tsx:41 | `revokeFundingMandate` | ui/views/c05.tsx:41 | `POST /api/v1/treasuries/{id}/funding-mandates/{id}/revoke` | `revoke` crates/api/src/c05.rs:27 |
| Mandate ids | ui/views/c05.tsx:56 | `createFundingPool` | ui/views/c05.tsx:58 | `POST /api/v1/treasuries/{id}/funding-pools` | `pool` crates/api/src/c05.rs:31 |
| Evaluate now | ui/views/c05.tsx:71 | `evaluateFundingPool` | ui/views/c05.tsx:71 | `POST /api/v1/treasuries/{id}/funding-pools/{id}/evaluate` | `evaluate` crates/api/src/c05.rs:32 |
| Check floor | ui/views/c05.tsx:86 | `proposeReplenishment` | ui/views/c05.tsx:86 | `POST /api/v1/treasuries/{id}/replenishments` | `replenish` crates/api/src/c05.rs:36 |

## `/app/governance`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page load) | ui/views/b01.tsx:45 | `getGovernance` | ui/views/b01.tsx:45 | `GET /api/v1/treasuries/{id}/governance` | `get_governance` crates/api/src/b01.rs:39 |
| (page code) | ui/views/b01.tsx:54 | `createGovernanceProposal` | ui/views/b01.tsx:54 | `POST /api/v1/treasuries/{id}/governance/proposals` | `propose` crates/api/src/b01.rs:43 |

## `/app/inbound`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page load) | ui/views/b05.tsx:8 | `listInboundReceivers` | ui/views/b05.tsx:8 | `GET /api/v1/treasuries/{id}/inbound/receivers` | `list_receivers` crates/api/src/b05.rs:26 |
| (page load) | ui/views/b05.tsx:9 | `listInboundObservations` | ui/views/b05.tsx:9 | `GET /api/v1/treasuries/{id}/inbound/observations` | `list_observations` crates/api/src/b05.rs:30 |
| Maximum net (atomic units) | ui/views/b05.tsx:62 | `registerInboundReceiver` | ui/views/b05.tsx:65 | `POST /api/v1/treasuries/{id}/inbound/receivers` | `register` crates/api/src/b05.rs:26 |

## `/app/incidents`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page code) | incidents.ts:26 | `listIncidents` | incidents.ts:26 | `GET /api/v1/treasuries/{id}/incidents` | **NOT REGISTERED** |

## `/app/invoices`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page code) | ui/views/invoices.tsx:68 | `allocateInvoice` | ui/views/invoices.tsx:68 | `POST /api/v1/treasuries/{id}/invoices/{id}/plans` | `plan_create` crates/api/src/main.rs:2646 |
| (page code) | ui/views/invoices.tsx:68 | `allocateInvoice` | ui/views/invoices.tsx:68 | `POST /api/v1/treasuries/{id}/plans/{id}/intents` | `plan_bind` crates/api/src/main.rs:2650 |
| (page code) | ui/views/invoices.tsx:68 | `allocateInvoice` | ui/views/invoices.tsx:68 | `POST /api/v1/treasuries/{id}/invoices/{id}/allocations` | `allocation_reserve` crates/api/src/main.rs:2642 |
| (page code) | ui/views/invoices.tsx:92 | `previewDispatch` | ui/views/invoices.tsx:92 | `POST /api/v1/treasuries/{id}/allocations/{id}/dispatch-check` | `allocation_dispatch_check` crates/api/src/main.rs:2654 |
| (page load) | ui/views/invoices.tsx:125 | `useSupplierDirectory` | ui/views/invoices.tsx:125 | `GET /api/v1/treasuries/{id}/suppliers` | `suppliers_list` crates/api/src/main.rs:2614 |
| (page load) | ui/views/invoices.tsx:125 | `useSupplierDirectory` | ui/views/invoices.tsx:125 | `GET /api/v1/treasuries/{id}/invoices` | `invoices_list` crates/api/src/main.rs:2618 |
| (page load) | ui/views/invoices.tsx:125 | `useSupplierDirectory` | ui/views/invoices.tsx:125 | `GET /api/v1/treasuries/{id}/suppliers/{id}/payees` | `payees_list` crates/api/src/main.rs:2630 |
| (page code) | ui/views/invoices.tsx:164 | `invoiceService.create` | ui/views/invoices.tsx:164 | `POST /api/v1/treasuries/{id}/invoices` | `invoices_create` crates/api/src/main.rs:2618 |
| (page code) | ui/views/invoices.tsx:184 | `invoiceService.import` | ui/views/invoices.tsx:184 | `POST /api/v1/treasuries/{id}/invoices/import` | `invoices_import` crates/api/src/main.rs:2622 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/approvals` | `approve_intent` crates/api/src/main.rs:2688 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/retry` | `retry_intent` crates/api/src/main.rs:2698 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/reclaim` | `reclaim_intent` crates/api/src/main.rs:2699 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/prepare` | `prepare_intent` crates/api/src/main.rs:2689 |
| Cancel intent | ui/views/approvals.tsx:184 | `cancelTransferIntent` | ui/views/approvals.tsx:78 | `POST /api/v1/intents/{id}/cancel` | `cancel_intent` crates/api/src/main.rs:2695 |
| (page load) | ui/views/approvals.tsx:265 | `useSupplierDirectory` | ui/views/approvals.tsx:265 | `GET /api/v1/treasuries/{id}/suppliers` | `suppliers_list` crates/api/src/main.rs:2614 |
| (page load) | ui/views/approvals.tsx:265 | `useSupplierDirectory` | ui/views/approvals.tsx:265 | `GET /api/v1/treasuries/{id}/invoices` | `invoices_list` crates/api/src/main.rs:2618 |
| (page load) | ui/views/approvals.tsx:265 | `useSupplierDirectory` | ui/views/approvals.tsx:265 | `GET /api/v1/treasuries/{id}/suppliers/{id}/payees` | `payees_list` crates/api/src/main.rs:2630 |
| Dispute / Accept | ui/views/approvals.tsx:339 | `invoiceService.decide` | ui/views/approvals.tsx:292 | `POST /api/v1/treasuries/{id}/invoices/{id}/decisions` | `invoice_decide` crates/api/src/main.rs:2626 |
| (page load) | ui/views/suppliers.tsx:43 | `requestJson` | ui/views/suppliers.tsx:43 | `GET /api/v1/assets` | `assets` crates/api/src/main.rs:2527 |
| (page load) | ui/views/suppliers.tsx:55 | `useSupplierDirectory` | ui/views/suppliers.tsx:55 | `GET /api/v1/treasuries/{id}/suppliers` | `suppliers_list` crates/api/src/main.rs:2614 |
| (page load) | ui/views/suppliers.tsx:55 | `useSupplierDirectory` | ui/views/suppliers.tsx:55 | `GET /api/v1/treasuries/{id}/invoices` | `invoices_list` crates/api/src/main.rs:2618 |
| (page load) | ui/views/suppliers.tsx:55 | `useSupplierDirectory` | ui/views/suppliers.tsx:55 | `GET /api/v1/treasuries/{id}/suppliers/{id}/payees` | `payees_list` crates/api/src/main.rs:2630 |
| (page code) | ui/views/suppliers.tsx:80 | `verifyPayeeWithSignature` | ui/views/suppliers.tsx:80 | `POST /api/v1/treasuries/{id}/payees/{id}/challenge` | `payee_challenge_endpoint` crates/api/src/main.rs:2634 |
| (page code) | ui/views/suppliers.tsx:80 | `verifyPayeeWithSignature` | ui/views/suppliers.tsx:80 | `POST /api/v1/treasuries/{id}/payees/{id}/verify` | `payee_verify_endpoint` crates/api/src/main.rs:2638 |
| (inline handler) | ui/views/suppliers.tsx:106 | `supplierService.create` | ui/views/suppliers.tsx:108 | `POST /api/v1/treasuries/{id}/suppliers` | `suppliers_create` crates/api/src/main.rs:2614 |
| (inline handler) | ui/views/suppliers.tsx:144 | `supplierService.revisePayee` | ui/views/suppliers.tsx:147 | `POST /api/v1/treasuries/{id}/suppliers/{id}/payees` | `payees_revise` crates/api/src/main.rs:2630 |

## `/app/ledger`

No service call found by this scan.


## `/app/limits`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page load) | ui/views/b02.tsx:21 | `getLimits` | ui/views/b02.tsx:21 | `GET /api/v1/treasuries/{id}/limits` | `get_limits` crates/api/src/b02.rs:377 |
| (page code) | ui/views/b02.tsx:28 | `createLimitProposal` | ui/views/b02.tsx:28 | `POST /api/v1/treasuries/{id}/limits/proposals` | `propose` crates/api/src/b02.rs:378 |
| Intent id | ui/views/b02.tsx:93 | `preflightLimits` | ui/views/b02.tsx:94 | `GET /api/v1/treasuries/{id}/limits/preflight` | `preflight` crates/api/src/b02.rs:382 |

## `/app/mandates`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page load) | ui/views/b04.tsx:32 | `getMandateAllowance` | ui/views/b04.tsx:32 | `GET /api/v1/treasuries/{id}/mandates/{id}/allowance` | `get_allowance` crates/api/src/b04.rs:34 |
| Place order | ui/views/b04.tsx:59 | `placeMandateOrder` | ui/views/b04.tsx:63 | `POST /api/v1/treasuries/{id}/mandates/{id}/orders` | `place_order` crates/api/src/b04.rs:35 |
| Machine signature | ui/views/b04.tsx:73 | `placeMachineOrder` | ui/views/b04.tsx:78 | `POST /api/v1/treasuries/{id}/mandates/{id}/machine-orders` | `machine_order` crates/api/src/b04.rs:36 |
| Trigger | ui/views/b04.tsx:86 | `runMandateDefense` | ui/views/b04.tsx:89 | `POST /api/v1/treasuries/{id}/mandates/{id}/defense` | `defend` crates/api/src/b04.rs:40 |
| Revoke mandate | ui/views/b04.tsx:93 | `revokeMandate` | ui/views/b04.tsx:96 | `POST /api/v1/treasuries/{id}/mandates/{id}/revoke` | `revoke_mandate` crates/api/src/b04.rs:33 |
| (page load) | ui/views/b04.tsx:105 | `getDepartment` | ui/views/b04.tsx:105 | `GET /api/v1/treasuries/{id}/departments/{id}` | `get_department` crates/api/src/b04.rs:30 |
| Amount | ui/views/b04.tsx:127 | `holdDepartmentBudget` | ui/views/b04.tsx:130 | `POST /api/v1/treasuries/{id}/departments/{id}/holds` | `human_hold` crates/api/src/b04.rs:31 |
| Decision signature | ui/views/b04.tsx:157 | `decideMandateOrder` | ui/views/b04.tsx:160 | `POST /api/v1/treasuries/{id}/mandate-orders/{id}/decision` | `decide` crates/api/src/b04.rs:41 |
| Order id | ui/views/b04.tsx:165 | `releaseMandateOrder` | ui/views/b04.tsx:167 | `POST /api/v1/treasuries/{id}/mandate-orders/{id}/release` | `release` crates/api/src/b04.rs:42 |
| Department id | ui/views/b04.tsx:189 | `createMandate` | ui/views/b04.tsx:194 | `POST /api/v1/treasuries/{id}/mandates` | `create_mandate` crates/api/src/b04.rs:32 |
| Limit | ui/views/b04.tsx:202 | `createDepartment` | ui/views/b04.tsx:205 | `POST /api/v1/treasuries/{id}/departments` | `create_department` crates/api/src/b04.rs:29 |

## `/app/onboarding`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| Connect wallet | ui/views/onboarding.tsx:469 | `issueWalletChallenge` | ui/views/onboarding.tsx:245 | `POST /api/v1/auth/challenge` | `challenge_endpoint` crates/api/src/main.rs:2529 |
| Verify wallet | ui/views/onboarding.tsx:475 | `verifyWalletSession` | ui/views/onboarding.tsx:267 | `POST /api/v1/auth/verify` | `verify_endpoint` crates/api/src/main.rs:2530 |
| Create treasury | ui/views/onboarding.tsx:520 | `createTreasuryDraftAsync` | ui/views/onboarding.tsx:298 | `POST /api/v1/treasuries` | `create_treasury` crates/api/src/main.rs:2565 |
| Link account | ui/views/onboarding.tsx:579 | `linkAccountAddressAsync` | ui/views/onboarding.tsx:331 | `POST /api/v1/treasuries/{id}/accounts` | `link_account` crates/api/src/main.rs:2570 |
| Link account | ui/views/onboarding.tsx:579 | `linkAccountAddressAsync` | ui/views/onboarding.tsx:331 | `POST /api/v1/treasuries/{id}/accounts/challenge` | `link_account_challenge` crates/api/src/main.rs:2574 |
| `handleRegisterOrg` | components/r3-org-panels.tsx:92 | `registerChallenge` | components/r3-org-panels.tsx:92 | `POST /api/v1/auth/register/challenge` | `register_challenge_endpoint` crates/api/src/main.rs:2536 |
| `handleRegisterOrg` | components/r3-org-panels.tsx:98 | `registerVerify` | components/r3-org-panels.tsx:98 | `POST /api/v1/auth/register/verify` | `register_verify_endpoint` crates/api/src/main.rs:2540 |
| `handleRegisterOrg` | components/r3-org-panels.tsx:107 | `refreshWorkspace` | components/r3-org-panels.tsx:107 | `GET /api/v1/me` | `me_endpoint` crates/api/src/main.rs:2552 |
| `handleAcceptInvite` | components/r3-org-panels.tsx:135 | `inviteChallenge` | components/r3-org-panels.tsx:135 | `POST /api/v1/auth/invitations/challenge` | `invite_challenge_endpoint` crates/api/src/main.rs:2544 |
| `handleAcceptInvite` | components/r3-org-panels.tsx:142 | `inviteAccept` | components/r3-org-panels.tsx:142 | `POST /api/v1/auth/invitations/accept` | `invite_accept_endpoint` crates/api/src/main.rs:2548 |
| `handleAcceptInvite` | components/r3-org-panels.tsx:150 | `refreshWorkspace` | components/r3-org-panels.tsx:150 | `GET /api/v1/me` | `me_endpoint` crates/api/src/main.rs:2552 |
| (page code) | components/r3-org-panels.tsx:331 | `listOrgMembers` | components/r3-org-panels.tsx:331 | `GET /api/v1/organizations/{id}/members` | `org_members_list` crates/api/src/main.rs:2553 |
| (page code) | components/r3-org-panels.tsx:332 | `listOrgInvitations` | components/r3-org-panels.tsx:332 | `GET /api/v1/organizations/{id}/invitations` | `org_invitations_list` crates/api/src/main.rs:2557 |
| `handleSwitchOrg` | components/r3-org-panels.tsx:377 | `selectOrganization` | components/r3-org-panels.tsx:377 | `POST /api/v1/auth/select-organization` | `select_org_endpoint` crates/api/src/main.rs:2532 |
| `handleSwitchOrg` | components/r3-org-panels.tsx:381 | `refreshWorkspace` | components/r3-org-panels.tsx:381 | `GET /api/v1/me` | `me_endpoint` crates/api/src/main.rs:2552 |
| `handleCreateInvite` | components/r3-org-panels.tsx:414 | `createOrgInvitation` | components/r3-org-panels.tsx:414 | `POST /api/v1/organizations/{id}/invitations` | `org_invitations_create` crates/api/src/main.rs:2557 |
| `handleRevokeInvite` | components/r3-org-panels.tsx:440 | `revokeOrgInvitation` | components/r3-org-panels.tsx:440 | `DELETE /api/v1/organizations/{id}/invitations/{id}` | `org_invitations_revoke` crates/api/src/main.rs:2561 |
| (page load) | ui/views/environment-values.ts:29 | `requestJson` | ui/views/environment-values.ts:29 | `GET /api/v1/assets` | `assets` crates/api/src/main.rs:2527 |

## `/app/orders`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page load) | ui/views/b08.tsx:149 | `useSupplierDirectory` | ui/views/b08.tsx:149 | `GET /api/v1/treasuries/{id}/suppliers` | `suppliers_list` crates/api/src/main.rs:2614 |
| (page load) | ui/views/b08.tsx:149 | `useSupplierDirectory` | ui/views/b08.tsx:149 | `GET /api/v1/treasuries/{id}/invoices` | `invoices_list` crates/api/src/main.rs:2618 |
| (page load) | ui/views/b08.tsx:149 | `useSupplierDirectory` | ui/views/b08.tsx:149 | `GET /api/v1/treasuries/{id}/suppliers/{id}/payees` | `payees_list` crates/api/src/main.rs:2630 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/approvals` | `approve_intent` crates/api/src/main.rs:2688 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/retry` | `retry_intent` crates/api/src/main.rs:2698 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/reclaim` | `reclaim_intent` crates/api/src/main.rs:2699 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/prepare` | `prepare_intent` crates/api/src/main.rs:2689 |
| Cancel intent | ui/views/approvals.tsx:184 | `cancelTransferIntent` | ui/views/approvals.tsx:78 | `POST /api/v1/intents/{id}/cancel` | `cancel_intent` crates/api/src/main.rs:2695 |
| (page load) | ui/views/approvals.tsx:265 | `useSupplierDirectory` | ui/views/approvals.tsx:265 | `GET /api/v1/treasuries/{id}/suppliers` | `suppliers_list` crates/api/src/main.rs:2614 |
| (page load) | ui/views/approvals.tsx:265 | `useSupplierDirectory` | ui/views/approvals.tsx:265 | `GET /api/v1/treasuries/{id}/invoices` | `invoices_list` crates/api/src/main.rs:2618 |
| (page load) | ui/views/approvals.tsx:265 | `useSupplierDirectory` | ui/views/approvals.tsx:265 | `GET /api/v1/treasuries/{id}/suppliers/{id}/payees` | `payees_list` crates/api/src/main.rs:2630 |
| Dispute / Accept | ui/views/approvals.tsx:339 | `invoiceService.decide` | ui/views/approvals.tsx:292 | `POST /api/v1/treasuries/{id}/invoices/{id}/decisions` | `invoice_decide` crates/api/src/main.rs:2626 |

## `/app`

No service call found by this scan.


## `/app/policies/new`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| Your role is read-only here. | ui/views/new-policy.tsx:414 | `createPolicyDraftAsync` | ui/views/new-policy.tsx:369 | `POST /api/v1/treasuries/{id}/policies` | `create_policy` crates/api/src/main.rs:2586 |
| (page load) | ui/views/environment-values.ts:29 | `requestJson` | ui/views/environment-values.ts:29 | `GET /api/v1/assets` | `assets` crates/api/src/main.rs:2527 |

## `/app/policies`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| Revoke / Activate | ui/views/policies.tsx:250 | `preparePolicyPhase` | ui/views/policies.tsx:129 | `POST /api/v1/treasuries/{id}/policies/{id}/activate` | `activate_policy` crates/api/src/main.rs:2598 |
| Revoke / Activate | ui/views/policies.tsx:250 | `preparePolicyPhase` | ui/views/policies.tsx:129 | `POST /api/v1/treasuries/{id}/policies/{id}/revoke` | `revoke_policy` crates/api/src/main.rs:2602 |
| Simulate | ui/views/policies.tsx:345 | `simulatePolicyRules` | ui/views/policies.tsx:157 | `POST /api/v1/treasuries/{id}/policies/{id}/simulate` | `simulate_policy` crates/api/src/main.rs:2594 |

## `/app/qualifications`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page code) | ui/views/c01.tsx:20 | `getQualifications` | ui/views/c01.tsx:20 | `GET /api/v1/treasuries/{id}/qualifications` | `qualifications` crates/api/src/c01.rs:17 |

## `/app/recovery`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| Retry deposit / Reclaim funds | ui/views/recovery.tsx:251 | `prepareIntentOperation` | ui/views/recovery.tsx:39 | `POST /api/v1/intents/{id}/approvals` | `approve_intent` crates/api/src/main.rs:2688 |
| Retry deposit / Reclaim funds | ui/views/recovery.tsx:251 | `prepareIntentOperation` | ui/views/recovery.tsx:39 | `POST /api/v1/intents/{id}/retry` | `retry_intent` crates/api/src/main.rs:2698 |
| Retry deposit / Reclaim funds | ui/views/recovery.tsx:251 | `prepareIntentOperation` | ui/views/recovery.tsx:39 | `POST /api/v1/intents/{id}/reclaim` | `reclaim_intent` crates/api/src/main.rs:2699 |
| Retry deposit / Reclaim funds | ui/views/recovery.tsx:251 | `prepareIntentOperation` | ui/views/recovery.tsx:39 | `POST /api/v1/intents/{id}/prepare` | `prepare_intent` crates/api/src/main.rs:2689 |

## `/app/risk`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page load) | ui/views/b03.tsx:10 | `getRisk` | ui/views/b03.tsx:10 | `GET /api/v1/treasuries/{id}/risk` | `risk_view` crates/api/src/b03.rs:1856 |
| Limits | ui/views/b03.tsx:63 | `setRiskLimits` | ui/views/b03.tsx:64 | `POST /api/v1/treasuries/{id}/risk/limits` | `set_limits` crates/api/src/b03.rs:1857 |
| Observed at | ui/views/b03.tsx:75 | `submitRiskObservation` | ui/views/b03.tsx:78 | `POST /api/v1/treasuries/{id}/risk/observations` | `submit_observation` crates/api/src/b03.rs:1858 |
| Expires at | ui/views/b03.tsx:92 | `submitRiskVerdict` | ui/views/b03.tsx:95 | `POST /api/v1/treasuries/{id}/risk/verdicts` | `submit_verdict` crates/api/src/b03.rs:1859 |
| Provider | ui/views/b03.tsx:102 | `resetRiskBreaker` | ui/views/b03.tsx:103 | `POST /api/v1/treasuries/{id}/risk/breakers/reset` | `reset_breaker` crates/api/src/b03.rs:1860 |
| Full asset id | ui/views/b03.tsx:110 | `acknowledgeDepeg` | ui/views/b03.tsx:111 | `POST /api/v1/treasuries/{id}/risk/depegs/ack` | `ack_depeg` crates/api/src/b03.rs:1861 |

## `/app/routing`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page code) | ui/views/b09.tsx:9 | `compareRoutes` | ui/views/b09.tsx:9 | `GET /api/v1/treasuries/{id}/routing/comparisons` | `comparisons` crates/api/src/b09.rs:20 |
| (page code) | ui/views/b09.tsx:10 | `getProviderStats` | ui/views/b09.tsx:10 | `GET /api/v1/treasuries/{id}/routing/provider-stats` | `provider_stats` crates/api/src/b09.rs:21 |

## `/app/settings`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| Pause transfers | ui/views/settings.tsx:110 | `toggleTreasuryPause` | ui/views/settings.tsx:110 | `POST /api/v1/treasuries/{id}/pause` | `pause_treasury` crates/api/src/main.rs:2710 |
| Pause transfers | ui/views/settings.tsx:110 | `toggleTreasuryPause` | ui/views/settings.tsx:110 | `POST /api/v1/treasuries/{id}/resume` | `resume_treasury` crates/api/src/main.rs:2714 |
| Resume transfers | ui/views/settings.tsx:117 | `toggleTreasuryPause` | ui/views/settings.tsx:117 | `POST /api/v1/treasuries/{id}/pause` | `pause_treasury` crates/api/src/main.rs:2710 |
| Resume transfers | ui/views/settings.tsx:117 | `toggleTreasuryPause` | ui/views/settings.tsx:117 | `POST /api/v1/treasuries/{id}/resume` | `resume_treasury` crates/api/src/main.rs:2714 |
| `handleRegisterOrg` | components/r3-org-panels.tsx:92 | `registerChallenge` | components/r3-org-panels.tsx:92 | `POST /api/v1/auth/register/challenge` | `register_challenge_endpoint` crates/api/src/main.rs:2536 |
| `handleRegisterOrg` | components/r3-org-panels.tsx:98 | `registerVerify` | components/r3-org-panels.tsx:98 | `POST /api/v1/auth/register/verify` | `register_verify_endpoint` crates/api/src/main.rs:2540 |
| `handleRegisterOrg` | components/r3-org-panels.tsx:107 | `refreshWorkspace` | components/r3-org-panels.tsx:107 | `GET /api/v1/me` | `me_endpoint` crates/api/src/main.rs:2552 |
| `handleAcceptInvite` | components/r3-org-panels.tsx:135 | `inviteChallenge` | components/r3-org-panels.tsx:135 | `POST /api/v1/auth/invitations/challenge` | `invite_challenge_endpoint` crates/api/src/main.rs:2544 |
| `handleAcceptInvite` | components/r3-org-panels.tsx:142 | `inviteAccept` | components/r3-org-panels.tsx:142 | `POST /api/v1/auth/invitations/accept` | `invite_accept_endpoint` crates/api/src/main.rs:2548 |
| `handleAcceptInvite` | components/r3-org-panels.tsx:150 | `refreshWorkspace` | components/r3-org-panels.tsx:150 | `GET /api/v1/me` | `me_endpoint` crates/api/src/main.rs:2552 |
| (page code) | components/r3-org-panels.tsx:331 | `listOrgMembers` | components/r3-org-panels.tsx:331 | `GET /api/v1/organizations/{id}/members` | `org_members_list` crates/api/src/main.rs:2553 |
| (page code) | components/r3-org-panels.tsx:332 | `listOrgInvitations` | components/r3-org-panels.tsx:332 | `GET /api/v1/organizations/{id}/invitations` | `org_invitations_list` crates/api/src/main.rs:2557 |
| `handleSwitchOrg` | components/r3-org-panels.tsx:377 | `selectOrganization` | components/r3-org-panels.tsx:377 | `POST /api/v1/auth/select-organization` | `select_org_endpoint` crates/api/src/main.rs:2532 |
| `handleSwitchOrg` | components/r3-org-panels.tsx:381 | `refreshWorkspace` | components/r3-org-panels.tsx:381 | `GET /api/v1/me` | `me_endpoint` crates/api/src/main.rs:2552 |
| `handleCreateInvite` | components/r3-org-panels.tsx:414 | `createOrgInvitation` | components/r3-org-panels.tsx:414 | `POST /api/v1/organizations/{id}/invitations` | `org_invitations_create` crates/api/src/main.rs:2557 |
| `handleRevokeInvite` | components/r3-org-panels.tsx:440 | `revokeOrgInvitation` | components/r3-org-panels.tsx:440 | `DELETE /api/v1/organizations/{id}/invitations/{id}` | `org_invitations_revoke` crates/api/src/main.rs:2561 |

## `/app/settlement`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page load) | ui/views/b06.tsx:13 | `getSettlementPlan` | ui/views/b06.tsx:13 | `GET /api/v1/treasuries/{id}/settlement-plans/{id}` | `read` crates/api/src/b06.rs:30 |
| Approve plan | ui/views/b06.tsx:57 | `approveSettlementPlan` | ui/views/b06.tsx:57 | `POST /api/v1/treasuries/{id}/settlement-plans/{id}/approvals` | `approve` crates/api/src/b06.rs:31 |
| Switch to self pay | ui/views/b06.tsx:58 | `selfPaySettlementPlan` | ui/views/b06.tsx:58 | `POST /api/v1/treasuries/{id}/settlement-plans/{id}/self-pay` | `self_pay` crates/api/src/b06.rs:33 |
| Adapter operation | ui/views/b06.tsx:67 | `lockSettlementDispatch` | ui/views/b06.tsx:70 | `POST /api/v1/treasuries/{id}/settlement-plans/{id}/dispatch-lock` | `lock` crates/api/src/b06.rs:34 |
| Resolution | ui/views/b06.tsx:78 | `resolveSettlementLeg` | ui/views/b06.tsx:81 | `POST /api/v1/treasuries/{id}/settlement-plans/{id}/legs/{id}/resolution` | `resolve` crates/api/src/b06.rs:35 |
| (page code) | ui/views/b06.tsx:93 | `amendSettlementPlan` | ui/views/b06.tsx:93 | `POST /api/v1/treasuries/{id}/settlement-plans/{id}/amend` | `amend` crates/api/src/b06.rs:32 |
| (page code) | ui/views/b06.tsx:122 | `createSettlementPlan` | ui/views/b06.tsx:122 | `POST /api/v1/treasuries/{id}/settlement-plans` | `create` crates/api/src/b06.rs:29 |

## `/app/suppliers`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page load) | ui/views/suppliers.tsx:43 | `requestJson` | ui/views/suppliers.tsx:43 | `GET /api/v1/assets` | `assets` crates/api/src/main.rs:2527 |
| (page load) | ui/views/suppliers.tsx:55 | `useSupplierDirectory` | ui/views/suppliers.tsx:55 | `GET /api/v1/treasuries/{id}/suppliers` | `suppliers_list` crates/api/src/main.rs:2614 |
| (page load) | ui/views/suppliers.tsx:55 | `useSupplierDirectory` | ui/views/suppliers.tsx:55 | `GET /api/v1/treasuries/{id}/invoices` | `invoices_list` crates/api/src/main.rs:2618 |
| (page load) | ui/views/suppliers.tsx:55 | `useSupplierDirectory` | ui/views/suppliers.tsx:55 | `GET /api/v1/treasuries/{id}/suppliers/{id}/payees` | `payees_list` crates/api/src/main.rs:2630 |
| (page code) | ui/views/suppliers.tsx:80 | `verifyPayeeWithSignature` | ui/views/suppliers.tsx:80 | `POST /api/v1/treasuries/{id}/payees/{id}/challenge` | `payee_challenge_endpoint` crates/api/src/main.rs:2634 |
| (page code) | ui/views/suppliers.tsx:80 | `verifyPayeeWithSignature` | ui/views/suppliers.tsx:80 | `POST /api/v1/treasuries/{id}/payees/{id}/verify` | `payee_verify_endpoint` crates/api/src/main.rs:2638 |
| (inline handler) | ui/views/suppliers.tsx:106 | `supplierService.create` | ui/views/suppliers.tsx:108 | `POST /api/v1/treasuries/{id}/suppliers` | `suppliers_create` crates/api/src/main.rs:2614 |
| (inline handler) | ui/views/suppliers.tsx:144 | `supplierService.revisePayee` | ui/views/suppliers.tsx:147 | `POST /api/v1/treasuries/{id}/suppliers/{id}/payees` | `payees_revise` crates/api/src/main.rs:2630 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/approvals` | `approve_intent` crates/api/src/main.rs:2688 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/retry` | `retry_intent` crates/api/src/main.rs:2698 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/reclaim` | `reclaim_intent` crates/api/src/main.rs:2699 |
| Reject / Approve | ui/views/approvals.tsx:175 | `prepareIntentOperation` | ui/views/approvals.tsx:56 | `POST /api/v1/intents/{id}/prepare` | `prepare_intent` crates/api/src/main.rs:2689 |
| Cancel intent | ui/views/approvals.tsx:184 | `cancelTransferIntent` | ui/views/approvals.tsx:78 | `POST /api/v1/intents/{id}/cancel` | `cancel_intent` crates/api/src/main.rs:2695 |
| (page load) | ui/views/approvals.tsx:265 | `useSupplierDirectory` | ui/views/approvals.tsx:265 | `GET /api/v1/treasuries/{id}/suppliers` | `suppliers_list` crates/api/src/main.rs:2614 |
| (page load) | ui/views/approvals.tsx:265 | `useSupplierDirectory` | ui/views/approvals.tsx:265 | `GET /api/v1/treasuries/{id}/invoices` | `invoices_list` crates/api/src/main.rs:2618 |
| (page load) | ui/views/approvals.tsx:265 | `useSupplierDirectory` | ui/views/approvals.tsx:265 | `GET /api/v1/treasuries/{id}/suppliers/{id}/payees` | `payees_list` crates/api/src/main.rs:2630 |
| Dispute / Accept | ui/views/approvals.tsx:339 | `invoiceService.decide` | ui/views/approvals.tsx:292 | `POST /api/v1/treasuries/{id}/invoices/{id}/decisions` | `invoice_decide` crates/api/src/main.rs:2626 |

## `/app/transfers/[intentId]`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| Prepare transaction | ui/views/transfer-detail.tsx:305 | `prepareIntentOperation` | ui/views/transfer-detail.tsx:305 | `POST /api/v1/intents/{id}/approvals` | `approve_intent` crates/api/src/main.rs:2688 |
| Prepare transaction | ui/views/transfer-detail.tsx:305 | `prepareIntentOperation` | ui/views/transfer-detail.tsx:305 | `POST /api/v1/intents/{id}/retry` | `retry_intent` crates/api/src/main.rs:2698 |
| Prepare transaction | ui/views/transfer-detail.tsx:305 | `prepareIntentOperation` | ui/views/transfer-detail.tsx:305 | `POST /api/v1/intents/{id}/reclaim` | `reclaim_intent` crates/api/src/main.rs:2699 |
| Prepare transaction | ui/views/transfer-detail.tsx:305 | `prepareIntentOperation` | ui/views/transfer-detail.tsx:305 | `POST /api/v1/intents/{id}/prepare` | `prepare_intent` crates/api/src/main.rs:2689 |
| Submit reference | ui/views/transfer-detail.tsx:313 | `prepareIntentOperation` | ui/views/transfer-detail.tsx:313 | `POST /api/v1/intents/{id}/approvals` | `approve_intent` crates/api/src/main.rs:2688 |
| Submit reference | ui/views/transfer-detail.tsx:313 | `prepareIntentOperation` | ui/views/transfer-detail.tsx:313 | `POST /api/v1/intents/{id}/retry` | `retry_intent` crates/api/src/main.rs:2698 |
| Submit reference | ui/views/transfer-detail.tsx:313 | `prepareIntentOperation` | ui/views/transfer-detail.tsx:313 | `POST /api/v1/intents/{id}/reclaim` | `reclaim_intent` crates/api/src/main.rs:2699 |
| Submit reference | ui/views/transfer-detail.tsx:313 | `prepareIntentOperation` | ui/views/transfer-detail.tsx:313 | `POST /api/v1/intents/{id}/prepare` | `prepare_intent` crates/api/src/main.rs:2689 |
| Cancel intent | ui/views/transfer-detail.tsx:321 | `cancelTransferIntent` | ui/views/transfer-detail.tsx:321 | `POST /api/v1/intents/{id}/cancel` | `cancel_intent` crates/api/src/main.rs:2695 |

## `/app/transfers/new`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page load) | ui/views/transfer-form.tsx:76 | `useSupplierDirectory` | ui/views/transfer-form.tsx:76 | `GET /api/v1/treasuries/{id}/suppliers` | `suppliers_list` crates/api/src/main.rs:2614 |
| (page load) | ui/views/transfer-form.tsx:76 | `useSupplierDirectory` | ui/views/transfer-form.tsx:76 | `GET /api/v1/treasuries/{id}/invoices` | `invoices_list` crates/api/src/main.rs:2618 |
| (page load) | ui/views/transfer-form.tsx:76 | `useSupplierDirectory` | ui/views/transfer-form.tsx:76 | `GET /api/v1/treasuries/{id}/suppliers/{id}/payees` | `payees_list` crates/api/src/main.rs:2630 |
| (inline handler) | ui/views/transfer-form.tsx:240 | `requestQuote` | ui/views/transfer-form.tsx:241 | `POST /api/v1/quotes` | `create_quote` crates/api/src/main.rs:2680 |
| (inline handler) | ui/views/transfer-form.tsx:260 | `createTransferIntent` | ui/views/transfer-form.tsx:262 | `POST /api/v1/treasuries/{id}/intents` | `create_intent` crates/api/src/main.rs:2681 |
| (inline handler) | ui/views/transfer-form.tsx:273 | `evaluateTransferIntent` | ui/views/transfer-form.tsx:275 | `POST /api/v1/intents/{id}/evaluate` | `evaluate_intent` crates/api/src/main.rs:2687 |
| (inline handler) | ui/views/transfer-form.tsx:273 | `evaluateTransferIntent` | ui/views/transfer-form.tsx:275 | `GET /api/v1/intents/{id}` | `intent_get` crates/api/src/main.rs:2685 |
| (inline handler) | ui/views/transfer-form.tsx:273 | `evaluateTransferIntent` | ui/views/transfer-form.tsx:275 | `GET /api/v1/intents/{id}/timeline` | `timeline_get` crates/api/src/main.rs:2686 |
| (page load) | ui/views/environment-values.ts:29 | `requestJson` | ui/views/environment-values.ts:29 | `GET /api/v1/assets` | `assets` crates/api/src/main.rs:2527 |

## `/app/transfers`

No service call found by this scan.


## `/app/treasuries`

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| Pause treasury | ui/views/treasuries.tsx:164 | `toggleTreasuryPause` | ui/views/treasuries.tsx:164 | `POST /api/v1/treasuries/{id}/pause` | `pause_treasury` crates/api/src/main.rs:2710 |
| Pause treasury | ui/views/treasuries.tsx:164 | `toggleTreasuryPause` | ui/views/treasuries.tsx:164 | `POST /api/v1/treasuries/{id}/resume` | `resume_treasury` crates/api/src/main.rs:2714 |
| Resume treasury | ui/views/treasuries.tsx:171 | `toggleTreasuryPause` | ui/views/treasuries.tsx:171 | `POST /api/v1/treasuries/{id}/pause` | `pause_treasury` crates/api/src/main.rs:2710 |
| Resume treasury | ui/views/treasuries.tsx:171 | `toggleTreasuryPause` | ui/views/treasuries.tsx:171 | `POST /api/v1/treasuries/{id}/resume` | `resume_treasury` crates/api/src/main.rs:2714 |
| (page code) | components/r3-funding-wizard.tsx:128 | `getPreparation` | components/r3-funding-wizard.tsx:128 | `GET /api/v1/preparations/{id}` | `preparation_get` crates/api/src/main.rs:2718 |
| (page code) | components/r3-funding-wizard.tsx:151 | `refreshWorkspace` | components/r3-funding-wizard.tsx:151 | `GET /api/v1/me` | `me_endpoint` crates/api/src/main.rs:2552 |
| Canonical asset | components/r3-funding-wizard.tsx:357 | `prepareFunding` | components/r3-funding-wizard.tsx:203 | `POST /api/v1/treasuries/{id}/funding/prepare` | `funding_prepare` crates/api/src/main.rs:2727 |
| (page code) | components/r3-funding-wizard.tsx:246 | `broadcastPreparation` | components/r3-funding-wizard.tsx:246 | `POST /api/v1/preparations/{id}/broadcast` | `preparation_broadcast` crates/api/src/main.rs:2719 |
| (page code) | components/r3-funding-wizard.tsx:264 | `getPreparation` | components/r3-funding-wizard.tsx:264 | `GET /api/v1/preparations/{id}` | `preparation_get` crates/api/src/main.rs:2718 |
| (page code) | components/r3-funding-wizard.tsx:278 | `refreshWorkspace` | components/r3-funding-wizard.tsx:278 | `GET /api/v1/me` | `me_endpoint` crates/api/src/main.rs:2552 |

## Shared shell (every `/app` page)

No service call found by this scan.


## Workspace load and refresh (`useTreasury`, every `/app` page)

| Control | At | SDK/client call | Call site | Endpoint | Handler |
|---|---|---|---|---|---|
| (page load / refresh) | src/client.ts:1893 | `hydrateWorkspaceFromApi` | src/client.ts:1893 | `GET /api/v1/routes` | `routes` crates/api/src/main.rs:2528 |
| (page load / refresh) | src/client.ts:1893 | `hydrateWorkspaceFromApi` | src/client.ts:1893 | `GET /api/v1/treasuries` | `treasuries_list` crates/api/src/main.rs:2565 |
| (page load / refresh) | src/client.ts:1893 | `hydrateWorkspaceFromApi` | src/client.ts:1893 | `GET /api/v1/treasuries/{id}/accounts` | `accounts_list` crates/api/src/main.rs:2570 |
| (page load / refresh) | src/client.ts:1893 | `hydrateWorkspaceFromApi` | src/client.ts:1893 | `GET /api/v1/treasuries/{id}/balances` | `balances_list` crates/api/src/main.rs:2582 |
| (page load / refresh) | src/client.ts:1893 | `hydrateWorkspaceFromApi` | src/client.ts:1893 | `GET /api/v1/treasuries/{id}/policies` | `policies_list` crates/api/src/main.rs:2586 |
| (page load / refresh) | src/client.ts:1893 | `hydrateWorkspaceFromApi` | src/client.ts:1893 | `GET /api/v1/treasuries/{id}/delegations` | `delegations_list` crates/api/src/main.rs:2606 |
| (page load / refresh) | src/client.ts:1893 | `hydrateWorkspaceFromApi` | src/client.ts:1893 | `GET /api/v1/treasuries/{id}/agent-proposals` | `proposals_list` crates/api/src/main.rs:2706 |
| (page load / refresh) | src/client.ts:1893 | `hydrateWorkspaceFromApi` | src/client.ts:1893 | `GET /api/v1/treasuries/{id}/intents` | `intents_list` crates/api/src/main.rs:2681 |
| (page load / refresh) | src/client.ts:1893 | `hydrateWorkspaceFromApi` | src/client.ts:1893 | `GET /api/v1/treasuries/{id}/ledger` | `ledger_list` crates/api/src/main.rs:2700 |
| (page load / refresh) | src/client.ts:1893 | `hydrateWorkspaceFromApi` | src/client.ts:1893 | `GET /api/v1/treasuries/{id}/audit-events` | `audit_list` crates/api/src/main.rs:2701 |
| (page load / refresh) | src/client.ts:1893 | `hydrateWorkspaceFromApi` | src/client.ts:1893 | `GET /api/v1/intents/{id}/timeline` | `timeline_get` crates/api/src/main.rs:2686 |
| (page load / refresh) | src/client.ts:1893 | `hydrateWorkspaceFromApi` | src/client.ts:1893 | `GET /api/v1/intents/{id}/receipt` | `receipt_get` crates/api/src/main.rs:2696 |
| (page load / refresh) | src/client.ts:1893 | `hydrateWorkspaceFromApi` | src/client.ts:1893 | `GET /api/v1/intents/{id}/recovery` | `recovery_get` crates/api/src/main.rs:2697 |
| (page load / refresh) | src/client.ts:1893 | `hydrateWorkspaceFromApi` | src/client.ts:1893 | `GET /api/v1/capabilities` | `capabilities` crates/api/src/main.rs:2525 |
