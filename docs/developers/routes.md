# Registered API routes

Generated on 2026-12-24 from `crates/api/src` router registrations: 190 operations.
Request, response, roles, idempotency and errors are in [`spec/openapi.yaml`](../../spec/openapi.yaml) and
[`openapi-r3.yaml`](openapi-r3.yaml). Registration does not show that a route was run on testnet;
see [web verification](../testing/web-verification.md).

In the OpenAPI files but not registered by the API:

- `DELETE /api/v1/treasuries/{}/webhooks/{}`
- `GET /api/v1/treasuries/{}/intents/{}/receipt`
- `GET /api/v1/treasuries/{}/webhooks`
- `POST /api/v1/treasuries/{}/incidents`
- `POST /api/v1/treasuries/{}/incidents/{}/resolve`
- `POST /api/v1/treasuries/{}/intents/{}/reject`
- `POST /api/v1/treasuries/{}/plans/{}/evaluate`
- `POST /api/v1/treasuries/{}/routes/{}/pause`
- `POST /api/v1/treasuries/{}/routes/{}/resume`
- `POST /api/v1/treasuries/{}/webhooks`

| Method | Path | Source |
|---|---|---|
| `GET` | `/api/v1/assets` | `main.rs` |
| `POST` | `/api/v1/auth/challenge` | `main.rs` |
| `POST` | `/api/v1/auth/invitations/accept` | `main.rs` |
| `POST` | `/api/v1/auth/invitations/challenge` | `main.rs` |
| `POST` | `/api/v1/auth/logout` | `main.rs` |
| `POST` | `/api/v1/auth/register/challenge` | `main.rs` |
| `POST` | `/api/v1/auth/register/verify` | `main.rs` |
| `POST` | `/api/v1/auth/select-organization` | `main.rs` |
| `POST` | `/api/v1/auth/verify` | `main.rs` |
| `GET` | `/api/v1/capabilities` | `main.rs` |
| `GET` | `/api/v1/intents/{intentId}` | `main.rs` |
| `POST` | `/api/v1/intents/{intentId}/approvals` | `main.rs` |
| `POST` | `/api/v1/intents/{intentId}/cancel` | `main.rs` |
| `POST` | `/api/v1/intents/{intentId}/evaluate` | `main.rs` |
| `POST` | `/api/v1/intents/{intentId}/prepare` | `main.rs` |
| `POST` | `/api/v1/intents/{intentId}/proposer-authorization` | `main.rs` |
| `GET` | `/api/v1/intents/{intentId}/receipt` | `main.rs` |
| `POST` | `/api/v1/intents/{intentId}/reclaim` | `main.rs` |
| `GET` | `/api/v1/intents/{intentId}/recovery` | `main.rs` |
| `POST` | `/api/v1/intents/{intentId}/retry` | `main.rs` |
| `POST` | `/api/v1/intents/{intentId}/submit` | `main.rs` |
| `GET` | `/api/v1/intents/{intentId}/timeline` | `main.rs` |
| `GET` | `/api/v1/me` | `main.rs` |
| `GET` | `/api/v1/networks` | `main.rs` |
| `GET` | `/api/v1/organizations/{orgId}/invitations` | `main.rs` |
| `POST` | `/api/v1/organizations/{orgId}/invitations` | `main.rs` |
| `DELETE` | `/api/v1/organizations/{orgId}/invitations/{invitationId}` | `main.rs` |
| `GET` | `/api/v1/organizations/{orgId}/members` | `main.rs` |
| `GET` | `/api/v1/preparations/{preparationId}` | `main.rs` |
| `POST` | `/api/v1/preparations/{preparationId}/broadcast` | `main.rs` |
| `POST` | `/api/v1/preparations/{preparationId}/transactions` | `main.rs` |
| `POST` | `/api/v1/public/receipts/{receiptId}/verify` | `main.rs` |
| `POST` | `/api/v1/quotes` | `main.rs` |
| `GET` | `/api/v1/routes` | `main.rs` |
| `GET` | `/api/v1/treasuries` | `main.rs` |
| `POST` | `/api/v1/treasuries` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/accounts` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/accounts` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/accounts/challenge` | `main.rs` |
| `DELETE` | `/api/v1/treasuries/{treasuryId}/accounts/{accountId}` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/agent-proposals` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/agent-proposals` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/agent-tool-proposals` | `c03.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/agent-tools/{tool}` | `c03.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/allocations/{allocationId}/cancel` | `b08.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/allocations/{allocationId}/dispatch-check` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/allocations/{allocationId}/disputes` | `b08.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/allocations/{allocationId}/rights` | `b08.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/attachments` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/attachments/{attachmentId}` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/audit-events` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/balances` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/delegations` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/delegations` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/delegations/{delegationId}/revoke` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/departments` | `b04.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/departments/{departmentId}` | `b04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/departments/{departmentId}/holds` | `b04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/disputes/{disputeId}/resolve` | `b08.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/erp-connections` | `c04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/erp-connections/{connectionId}/events` | `c04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/erp-connections/{connectionId}/imports` | `c04.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/erp-connections/{connectionId}/objects/{externalId}` | `c04.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/evidence` | `b07.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/evidence` | `b07.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/evidence/access-log` | `b07.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/evidence/grants` | `b07.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/evidence/grants` | `b07.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/evidence/grants/{grantId}/revoke` | `b07.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/evidence/rules` | `b07.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/evidence/sources` | `b07.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/evidence/sources` | `b07.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/evidence/sources/{sourceId}/keys` | `b07.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/evidence/sources/{sourceId}/keys/{keyId}/revoke` | `b07.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/attestations` | `b07.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/disclosure` | `b07.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/document` | `b07.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/payment` | `b07.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/evidence/{evidenceId}/reviews` | `b07.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/funding/prepare` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/governance` | `b01.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/governance/proposals` | `b01.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/governance/proposals` | `b01.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/governance/proposals/{proposalId}` | `b01.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/inbound/observations` | `b05.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/inbound/receivers` | `b05.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/inbound/receivers` | `b05.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/incidents` | `incidents.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/intents` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/intents` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/intents/{intentId}/shares` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/invoice-batches` | `b08.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/invoice-batches/dry-run` | `b08.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/invoices` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/invoices` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/invoices/import` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/allocations` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/decisions` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/evidence-acceptance` | `b07.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/milestones` | `b08.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/milestones` | `b08.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/milestones/{milestoneId}/verdicts` | `b08.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/invoices/{invoiceId}/plans` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/ledger` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/limits` | `b02.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/limits/preflight` | `b02.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/limits/proposals` | `b02.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/mandate-orders/{orderId}/decision` | `b04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/mandate-orders/{orderId}/release` | `b04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/mandates` | `b04.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/mandates/{mandateId}/allowance` | `b04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/mandates/{mandateId}/defense` | `b04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/mandates/{mandateId}/machine-orders` | `b04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/mandates/{mandateId}/orders` | `b04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/mandates/{mandateId}/revoke` | `b04.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/members` | `main.rs` |
| `DELETE` | `/api/v1/treasuries/{treasuryId}/members/{userId}` | `main.rs` |
| `PUT` | `/api/v1/treasuries/{treasuryId}/members/{userId}` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/milestone-sources` | `b08.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/milestone-sources/{sourceId}/revoke` | `b08.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/orders` | `b08.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/orders/{orderId}` | `b08.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/orders/{orderId}/decision` | `b08.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/orders/{orderId}/documents` | `b08.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/orders/{orderId}/invoice` | `b08.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/orders/{orderId}/revisions` | `b08.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/pause` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/payees/{payeeId}/challenge` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/payees/{payeeId}/verify` | `main.rs` |
| `DELETE` | `/api/v1/treasuries/{treasuryId}/payroll-rights/{userId}` | `c04.rs` |
| `PUT` | `/api/v1/treasuries/{treasuryId}/payroll-rights/{userId}` | `c04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/payroll-runs` | `c04.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/payroll-runs/{runId}/export` | `c04.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/payroll-runs/{runId}/payslips/{employeeId}` | `c04.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/payroll-runs/{runId}/summary` | `c04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/plans/{planId}/intents` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/policies` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/policies` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/policies/{policyId}` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/policies/{policyId}/activate` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/policies/{policyId}/revoke` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/policies/{policyId}/simulate` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/recurring` | `c04.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/recurring/{scheduleId}` | `c04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/recurring/{scheduleId}/run` | `c04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/recurring/{scheduleId}/skip` | `c04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/recurring/{scheduleId}/stop` | `c04.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/reports` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/resume` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/risk` | `b03.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/risk/breakers/reset` | `b03.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/risk/depegs/ack` | `b03.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/risk/limits` | `b03.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/risk/observations` | `b03.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/risk/verdicts` | `b03.rs` |
| `PUT` | `/api/v1/treasuries/{treasuryId}/settlement-adapters` | `b06.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/settlement-plans` | `b06.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/settlement-plans/{planId}` | `b06.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/amend` | `b06.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/approvals` | `b06.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/dispatch-lock` | `b06.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/legs/{position}/resolution` | `b06.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/settlement-plans/{planId}/self-pay` | `b06.rs` |
| `DELETE` | `/api/v1/treasuries/{treasuryId}/shares/{receiptId}` | `main.rs` |
| `PUT` | `/api/v1/treasuries/{treasuryId}/sponsor-allowance` | `b06.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/suppliers` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/suppliers` | `main.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/suppliers/{supplierId}/payees` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/suppliers/{supplierId}/payees` | `main.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/webhook-endpoints` | `c04.rs` |
| `DELETE` | `/api/v1/treasuries/{treasuryId}/webhook-endpoints/{webhookId}` | `c04.rs` |
| `GET` | `/api/v1/treasuries/{treasuryId}/webhook-endpoints/{webhookId}/deliveries` | `c04.rs` |
| `POST` | `/api/v1/treasuries/{treasuryId}/webhook-endpoints/{webhookId}/verify` | `c04.rs` |
| `GET` | `/api/v1/treasuries/{treasury_id}/exposure` | `c02.rs` |
| `GET` | `/api/v1/treasuries/{treasury_id}/forecasts` | `c06.rs` |
| `POST` | `/api/v1/treasuries/{treasury_id}/forecasts` | `c06.rs` |
| `POST` | `/api/v1/treasuries/{treasury_id}/funding-mandates` | `c05.rs` |
| `POST` | `/api/v1/treasuries/{treasury_id}/funding-mandates/{id}/revoke` | `c05.rs` |
| `POST` | `/api/v1/treasuries/{treasury_id}/funding-pools` | `c05.rs` |
| `POST` | `/api/v1/treasuries/{treasury_id}/funding-pools/{id}/evaluate` | `c05.rs` |
| `GET` | `/api/v1/treasuries/{treasury_id}/qualifications` | `c01.rs` |
| `POST` | `/api/v1/treasuries/{treasury_id}/replenishments` | `c05.rs` |
| `GET` | `/api/v1/treasuries/{treasury_id}/routing/comparisons` | `b09.rs` |
| `GET` | `/api/v1/treasuries/{treasury_id}/routing/provider-stats` | `b09.rs` |
| `GET` | `/api/v1/treasuries/{treasury_id}/stress` | `c02.rs` |
| `POST` | `/api/v1/treasuries/{treasury_id}/valuations` | `c02.rs` |
| `GET` | `/healthz` | `main.rs` |
| `GET` | `/metrics` | `main.rs` |
| `GET` | `/readyz` | `main.rs` |
