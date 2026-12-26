# API reference

Tallyrail exposes OpenAPI `3.1.0` JSON endpoints (`API 1.0.0`) over same-origin HTTPS (or loopback in local mode).

## Prerequisites

- Authenticated mutations require `__Host-orbitra` session cookie, `Idempotency-Key` UUID, and `X-Orbitra-CSRF` header.
- Maximum JSON body size is `64 KiB`.

## Worked example

- Public read endpoints: `GET /healthz`, `GET /readyz`, `GET /api/v1/capabilities`, `GET /api/v1/networks`, `GET /api/v1/assets`, `GET /api/v1/routes`.
- Auth endpoints: `POST /api/v1/auth/challenge`, `POST /api/v1/auth/verify`, `POST /api/v1/auth/logout`, `GET /api/v1/me`.
- Intent lifecycle: `POST /api/v1/quotes`, `POST /api/v1/treasuries/{id}/intents`, `POST .../evaluate`, `POST .../approvals`, `POST .../prepare`, `POST .../submit`, `GET .../receipt`, `GET .../recovery`.
- Incident records: `GET /api/v1/treasuries/{id}/incidents` (`ADMIN`, `OPERATOR`, `AUDITOR`; `limit` and `cursor`). Read-only: assign and resolve are not served.

## Expected result

Responses conform strictly to `spec/openapi.yaml` and `packages/generated-types`.

Every registered method and path is listed in [Registered API routes](https://github.com/Zerovant-Labs/tallyrail/blob/main/docs/developers/routes.md), with the OpenAPI operations that the API does not serve.

## Failure path

Reusing an `Idempotency-Key` with a changed body returns `409 IDEMPOTENCY_MISMATCH`. The deployed release has no webhook endpoints. R4 adds them locally; see [Events and webhooks](./events-webhooks.md).

## Related evidence

Live testnet proof records `L01`-`L08` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and `config/testnet.r2.1.manifest.json` (`ORBITRA_MODE=TESTNET`; omitted when `ORBITRA_MODE=LOCAL`).

## R3 API extension (12 operations)

Additive R3 endpoints implemented in `crates/api/src/{auth_r3,org_r3,prep_r3}.rs` and specified 1:1 in [openapi-r3.yaml](./openapi-r3.yaml) (`3.0.0-r3`). Public testnet only; unaudited; test assets only. Under narrowed scope exception `SE-R3-01`, EVM wallets use browser EIP-6963 without mobile EVM WalletConnect QR, while Stellar supports Varial (formerly Freighter), xBull, Hana, Albedo, LOBSTR, and lazy-loaded Stellar WalletConnect QR inside `/app`.

### Authentication and organization onboarding

- `POST /api/v1/auth/register/challenge` - public (Origin and Fetch-Metadata enforced). Issues a single-use SEP-10 challenge (`200`, `400`, `429`, `503`).
- `POST /api/v1/auth/register/verify` - public. Verifies SEP-10 Ed25519 XDR proof, creates organization and `ADMIN` user, sets `__Host-orbitra` cookie and `X-Orbitra-CSRF` (`201`, `400`, `401`, `409`, `429`, `503`).
- `POST /api/v1/auth/invitations/challenge` - public. Issues a single-use SEP-10 challenge bound to an invitation token; unknown valid-shape tokens return uniform `401` (`200`, `400`, `401`, `429`, `503`).
- `POST /api/v1/auth/invitations/accept` - public. Verifies SEP-10 proof, consumes invitation atomically, creates member, issues session cookie and CSRF (`200`, `400`, `401`, `409`, `429`, `503`).
- `POST /api/v1/auth/select-organization` - requires `__Host-orbitra`, `X-Orbitra-CSRF`, `Idempotency-Key`. Switches active organization and rotates session cookie and CSRF (`200`, `400`, `401`, `403`, `503`).

### Members and single-use invitations

- `GET /api/v1/organizations/{orgId}/members` - `ADMIN` session cookie. Returns `{ items: User[] }` (`200`, `401`, `403`).
- `GET /api/v1/organizations/{orgId}/invitations` - `ADMIN` session cookie. Returns `{ items: InvitationSummary[] }`; never exposes plaintext tokens or `tokenHash` (`200`, `401`, `403`).
- `POST /api/v1/organizations/{orgId}/invitations` - `ADMIN` session cookie, `X-Orbitra-CSRF`, `Idempotency-Key`. Max 24h TTL; returns plaintext `token` once only (`201`, `400`, `401`, `403`, `409`).
- `DELETE /api/v1/organizations/{orgId}/invitations/{invitationId}` - `ADMIN` session cookie, `X-Orbitra-CSRF`, `Idempotency-Key`. Revokes an unused invitation (`200`, `401`, `403`, `404`, `409`).

### Treasury members

A grant narrows an organization user to read-only on one treasury. A user without a grant keeps the organization role there.

- `GET /api/v1/treasuries/{treasuryId}/members` - `ADMIN` session cookie. Returns `{ items: TreasuryMember[] }`, narrowed users only (`200`, `400`, `401`, `403`, `404`, `503`).
- `PUT /api/v1/treasuries/{treasuryId}/members/{userId}` - `ADMIN` session cookie, `X-Orbitra-CSRF`, `Idempotency-Key`. Body `{ "role": "AUDITOR" }`. Returns `TreasuryMemberChange` (`200`, `400`, `401`, `403`, `404`, `413`, `503`).
- `DELETE /api/v1/treasuries/{treasuryId}/members/{userId}` - `ADMIN` session cookie, `X-Orbitra-CSRF`, `Idempotency-Key`. Removes the narrowing and restores the organization role; it does not remove access (`200`, `400`, `401`, `403`, `404`, `413`, `503`).

`changed` is absent when the server runs without a database.

### Persisted preparations, relay broadcast, and funding

- `GET /api/v1/preparations/{preparationId}` - authenticated org-scoped session cookie. Returns persisted `PreparationDetail` (`200`, `401`, `403`, `404`).
- `POST /api/v1/preparations/{preparationId}/broadcast` - session cookie, `X-Orbitra-CSRF`, `Idempotency-Key`. Checks exact Soroban `TransactionEnvelope` equality and Ed25519 signature before RPC relay (`202`, `400`, `401`, `403`, `404`, `409`, `422`, `429`, `502`, `503`). On `502` (`SUBMISSION_UNKNOWN`), do not resend; wait for reconciliation.
- `POST /api/v1/treasuries/{treasuryId}/funding/prepare` - session cookie, `X-Orbitra-CSRF`, `Idempotency-Key`. Prepares `TreasuryPolicy::approve_funding` XDR via Soroban RPC simulation; fails closed `503` in `TESTNET` when RPC, contract, or simulation is unavailable (`200`, `400`, `401`, `403`, `404`, `503`).

### SDK parity

TypeScript helpers live in `@orbitra/sdk/r3` (`packages/sdk/src/r3.ts`) and Rust helpers in `orbitra_sdk::r3` (`crates/sdk/src/r3.rs`).

## Governance, limits, risk, evidence, orders and enterprise (SDK 1.3.0)

| Method | Path | Operation |
|---|---|---|
| GET | `/api/v1/treasuries/{treasuryId}/governance` | `getGovernance` |
| GET | `/api/v1/treasuries/{treasuryId}/governance/proposals` | `listGovernanceProposals` |
| GET | `/api/v1/treasuries/{treasuryId}/governance/proposals/{proposalId}` | `getGovernanceProposal` |
| POST | `/api/v1/treasuries/{treasuryId}/governance/proposals` | `createGovernanceProposal` |
| GET | `/api/v1/treasuries/{treasuryId}/limits` | `getLimits` |
| GET | `/api/v1/treasuries/{treasuryId}/limits/preflight` | `preflightLimits` |
| POST | `/api/v1/treasuries/{treasuryId}/limits/proposals` | `createLimitProposal` |
| GET | `/api/v1/treasuries/{treasuryId}/risk` | `getRisk` |
| POST | `/api/v1/treasuries/{treasuryId}/risk/limits` | `setRiskLimits` |
| POST | `/api/v1/treasuries/{treasuryId}/risk/observations` | `submitRiskObservation` |
| POST | `/api/v1/treasuries/{treasuryId}/risk/verdicts` | `submitRiskVerdict` |
| POST | `/api/v1/treasuries/{treasuryId}/risk/breakers/reset` | `resetRiskBreaker` |
| POST | `/api/v1/treasuries/{treasuryId}/risk/depegs/ack` | `acknowledgeDepeg` |
| GET | `/api/v1/treasuries/{treasuryId}/evidence/sources` | `listEvidenceSources` |
| POST | `/api/v1/treasuries/{treasuryId}/evidence/sources` | `createEvidenceSource` |
| POST | `/api/v1/treasuries/{treasuryId}/evidence/sources/{sourceId}/keys` | `createEvidenceKey` |
| POST | `/api/v1/treasuries/{treasuryId}/evidence/sources/{sourceId}/keys/{keyId}/revoke` | `revokeEvidenceKey` |
| POST | `/api/v1/treasuries/{treasuryId}/evidence/rules` | `publishEvidenceRule` |
| GET | `/api/v1/treasuries/{treasuryId}/evidence` | `listEvidence` |
| POST | `/api/v1/treasuries/{treasuryId}/evidence` | `submitEvidence` |
| POST | `/api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/attestations` | `attestEvidence` |
| POST | `/api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/reviews` | `reviewEvidence` |
| POST | `/api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/payment` | `consumeEvidencePayment` |
| GET | `/api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/disclosure` | `discloseEvidence` |
| GET | `/api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/document` | `downloadEvidenceDocument` |
| POST | `/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/evidence-acceptance` | `acceptInvoiceEvidence` |
| GET | `/api/v1/treasuries/{treasuryId}/evidence/grants` | `listEvidenceGrants` |
| POST | `/api/v1/treasuries/{treasuryId}/evidence/grants` | `createEvidenceGrant` |
| POST | `/api/v1/treasuries/{treasuryId}/evidence/grants/{grantId}/revoke` | `revokeEvidenceGrant` |
| GET | `/api/v1/treasuries/{treasuryId}/evidence/access-log` | `listEvidenceAccess` |
| POST | `/api/v1/treasuries/{treasuryId}/orders` | `createOrder` |
| GET | `/api/v1/treasuries/{treasuryId}/orders/{orderId}` | `getOrder` |
| POST | `/api/v1/treasuries/{treasuryId}/orders/{orderId}/revisions` | `reviseOrder` |
| POST | `/api/v1/treasuries/{treasuryId}/orders/{orderId}/decision` | `decideOrder` |
| POST | `/api/v1/treasuries/{treasuryId}/orders/{orderId}/invoice` | `linkOrderInvoice` |
| POST | `/api/v1/treasuries/{treasuryId}/orders/{orderId}/documents` | `addOrderDocument` |
| POST | `/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/milestones` | `putMilestones` |
| GET | `/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/milestones` | `getMilestones` |
| POST | `/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/milestones/{milestoneId}/verdicts` | `addMilestoneVerdict` |
| POST | `/api/v1/treasuries/{treasuryId}/milestone-sources` | `createMilestoneSource` |
| POST | `/api/v1/treasuries/{treasuryId}/milestone-sources/{sourceId}/revoke` | `revokeMilestoneSource` |
| POST | `/api/v1/treasuries/{treasuryId}/invoice-batches/dry-run` | `dryRunInvoiceBatch` |
| POST | `/api/v1/treasuries/{treasuryId}/invoice-batches` | `commitInvoiceBatch` |
| GET | `/api/v1/treasuries/{treasuryId}/allocations/{allocationId}/rights` | `getAllocationRights` |
| POST | `/api/v1/treasuries/{treasuryId}/allocations/{allocationId}/cancel` | `cancelAllocation` |
| POST | `/api/v1/treasuries/{treasuryId}/allocations/{allocationId}/disputes` | `openPaymentDispute` |
| POST | `/api/v1/treasuries/{treasuryId}/disputes/{disputeId}/resolve` | `resolvePaymentDispute` |
| POST | `/api/v1/treasuries/{treasuryId}/recurring` | `createRecurringSchedule` |
| GET | `/api/v1/treasuries/{treasuryId}/recurring/{scheduleId}` | `getRecurringSchedule` |
| POST | `/api/v1/treasuries/{treasuryId}/recurring/{scheduleId}/run` | `runRecurringSchedule` |
| POST | `/api/v1/treasuries/{treasuryId}/recurring/{scheduleId}/skip` | `skipRecurringSchedule` |
| POST | `/api/v1/treasuries/{treasuryId}/recurring/{scheduleId}/stop` | `stopRecurringSchedule` |
| POST | `/api/v1/treasuries/{treasuryId}/payroll-runs` | `createPayrollRun` |
| GET | `/api/v1/treasuries/{treasuryId}/payroll-runs/{runId}/summary` | `getPayrollSummary` |
| GET | `/api/v1/treasuries/{treasuryId}/payroll-runs/{runId}/export` | `exportPayrollRun` |
| GET | `/api/v1/treasuries/{treasuryId}/payroll-runs/{runId}/payslips/{employeeId}` | `getPayslip` |
| PUT | `/api/v1/treasuries/{treasuryId}/payroll-rights/{userId}` | `grantPayrollExportRight` |
| DELETE | `/api/v1/treasuries/{treasuryId}/payroll-rights/{userId}` | `revokePayrollExportRight` |
| POST | `/api/v1/treasuries/{treasuryId}/erp-connections` | `createErpConnection` |
| POST | `/api/v1/treasuries/{treasuryId}/erp-connections/{connectionId}/imports` | `importErpInvoice` |
| POST | `/api/v1/treasuries/{treasuryId}/erp-connections/{connectionId}/events` | `recordErpEvent` |
| GET | `/api/v1/treasuries/{treasuryId}/erp-connections/{connectionId}/objects/{externalId}` | `getErpObject` |
| POST | `/api/v1/treasuries/{treasuryId}/webhook-endpoints` | `createWebhookEndpoint` |
| POST | `/api/v1/treasuries/{treasuryId}/webhook-endpoints/{webhookId}/verify` | `verifyWebhookEndpoint` |
| DELETE | `/api/v1/treasuries/{treasuryId}/webhook-endpoints/{webhookId}` | `disableWebhookEndpoint` |
| GET | `/api/v1/treasuries/{treasuryId}/webhook-endpoints/{webhookId}/deliveries` | `listWebhookDeliveries` |

## Mandates, inbound, settlement plans, routing, risk reports, agent tools, funding and forecasts (SDK 1.4.0)

| Method | Path | Operation |
|---|---|---|
| POST | `/api/v1/treasuries/{treasuryId}/departments` | `createDepartment` |
| GET | `/api/v1/treasuries/{treasuryId}/departments/{departmentId}` | `getDepartment` |
| POST | `/api/v1/treasuries/{treasuryId}/departments/{departmentId}/holds` | `holdDepartmentBudget` |
| POST | `/api/v1/treasuries/{treasuryId}/mandates` | `createMandate` |
| POST | `/api/v1/treasuries/{treasuryId}/mandates/{mandateId}/revoke` | `revokeMandate` |
| GET | `/api/v1/treasuries/{treasuryId}/mandates/{mandateId}/allowance` | `getMandateAllowance` |
| POST | `/api/v1/treasuries/{treasuryId}/mandates/{mandateId}/orders` | `placeMandateOrder` |
| POST | `/api/v1/treasuries/{treasuryId}/mandates/{mandateId}/machine-orders` | `placeMachineOrder` |
| POST | `/api/v1/treasuries/{treasuryId}/mandates/{mandateId}/defense` | `runMandateDefense` |
| POST | `/api/v1/treasuries/{treasuryId}/mandate-orders/{orderId}/decision` | `decideMandateOrder` |
| POST | `/api/v1/treasuries/{treasuryId}/mandate-orders/{orderId}/release` | `releaseMandateOrder` |
| GET | `/api/v1/treasuries/{treasuryId}/inbound/receivers` | `listInboundReceivers` |
| POST | `/api/v1/treasuries/{treasuryId}/inbound/receivers` | `registerInboundReceiver` |
| GET | `/api/v1/treasuries/{treasuryId}/inbound/observations` | `listInboundObservations` |
| POST | `/api/v1/treasuries/{treasuryId}/settlement-plans` | `createSettlementPlan` |
| GET | `/api/v1/treasuries/{treasuryId}/settlement-plans/{planId}` | `getSettlementPlan` |
| POST | `/api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/approvals` | `approveSettlementPlan` |
| POST | `/api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/amend` | `amendSettlementPlan` |
| POST | `/api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/self-pay` | `selfPaySettlementPlan` |
| POST | `/api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/dispatch-lock` | `lockSettlementDispatch` |
| POST | `/api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/legs/{position}/resolution` | `resolveSettlementLeg` |
| PUT | `/api/v1/treasuries/{treasuryId}/sponsor-allowance` | `setSponsorAllowance` |
| PUT | `/api/v1/treasuries/{treasuryId}/settlement-adapters` | `setSettlementAdapter` |
| GET | `/api/v1/treasuries/{treasuryId}/routing/comparisons` | `compareRoutes` |
| GET | `/api/v1/treasuries/{treasuryId}/routing/provider-stats` | `getProviderStats` |
| GET | `/api/v1/treasuries/{treasuryId}/qualifications` | `getQualifications` |
| POST | `/api/v1/treasuries/{treasuryId}/valuations` | `approveValuation` |
| GET | `/api/v1/treasuries/{treasuryId}/exposure` | `getExposure` |
| GET | `/api/v1/treasuries/{treasuryId}/stress` | `getLiquidityStress` |
| POST | `/api/v1/treasuries/{treasuryId}/agent-tools/{tool}` | `callAgentTool` |
| GET | `/api/v1/treasuries/{treasuryId}/agent-tool-proposals` | `listAgentToolProposals` |
| POST | `/api/v1/treasuries/{treasuryId}/funding-mandates` | `createFundingMandate` |
| POST | `/api/v1/treasuries/{treasuryId}/funding-mandates/{id}/revoke` | `revokeFundingMandate` |
| POST | `/api/v1/treasuries/{treasuryId}/funding-pools` | `createFundingPool` |
| POST | `/api/v1/treasuries/{treasuryId}/funding-pools/{id}/evaluate` | `evaluateFundingPool` |
| POST | `/api/v1/treasuries/{treasuryId}/replenishments` | `proposeReplenishment` |
| POST | `/api/v1/treasuries/{treasuryId}/forecasts` | `createForecast` |
| GET | `/api/v1/treasuries/{treasuryId}/forecasts` | `getForecasts` |

## R4 routes (local only)

Not released, not run on testnet and not independently reviewed. [`spec/openapi.yaml`](https://github.com/Zerovant-Labs/tallyrail/blob/main/spec/openapi.yaml) is the contract for requests, responses and errors. All paths start with `/api/v1/treasuries/{treasuryId}/`.

- Controls: `governance`, `limits`, `pause`, `resume`, `risk`, `exposure`, `valuations`, `stress`, `evidence`, `shares`, `disputes`
- Payments: `suppliers`, `payees`, `attachments`, `invoices`, `invoice-batches`, `erp-connections`, `recurring`, `payroll-runs`, `allocations`
- Mandates and funding: `departments`, `mandates`, `orders`, `mandate-orders`, `funding`, `funding-mandates`, `funding-pools`, `milestone-sources`, `replenishments`, `sponsor-allowance`
- Settlement: `inbound`, `settlement-plans`, `settlement-adapters`, `plans`, `routing`, `routes`, `qualifications`, `forecasts`
- Agents and integration: `agent-tools`, `agent-tool-proposals`, `webhook-endpoints`

Inbound payments stay held and plan legs never report a result, because no chain observer exists.
