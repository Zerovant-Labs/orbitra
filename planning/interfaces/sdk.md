# API 1.0.0
Use `new Orbitra({baseUrl,fetch,csrf,timeoutMs:10000})` from @orbitra/sdk and `orbitra_sdk::Client::new(base_url, transport)`. Same-origin HTTPS except loopback. Generate components and operations from OpenAPI with openapi-typescript. Rust consumes the same schema via L0 bindings. Each operationId below is a method taking one object with path, query, headers and body as declared. Rust methods use snake_case and typed request records. Return Promise<ResponseFor<operationId>> or Rust Result<Response,OrbitraError>, preserving HTTP status including pending. OrbitraError carries Error schema and status. Poll timeline every 5s, back off to 30s after two minutes, stop automatically at 30 min or hidden tab, show last observed time and allow manual resume. Retry GET twice with jitter, respect Retry-After. Never auto-retry signing or submission.

`await client.intent({path:{intentId}})` reads evidence. All HTTP examples under fixtures/http.json use synthetic placeholder encodings for schema tests only. Code samples require the generated client and a real testnet session at G5. No P webhook calls exposed by H clients.

| Method | Route | Permission | Body | Success | Authority or effect | Case |
|---|---|---|---|---|---|---|
| health | GET /healthz | PUBLIC | - | 200 HealthResponse | liveness | API-01 |
| ready | GET /readyz | PUBLIC | - | 200 HealthResponse | dependencies and cursor freshness | API-02 |
| capabilities | GET /api/v1/capabilities | PUBLIC | - | 200 Capabilities | approved release | API-03 |
| networks | GET /api/v1/networks | PUBLIC | - | 200 NetworkPage | manifest | API-04 |
| assets | GET /api/v1/assets | PUBLIC | - | 200 AssetPage | manifest | API-05 |
| routes | GET /api/v1/routes | PUBLIC | - | 200 RouteCapabilityPage | runtime verification | API-06 |
| challenge | POST /api/v1/auth/challenge | PUBLIC | ChallengeRequest | 200 Challenge | store single-use challenge | API-07 |
| verify | POST /api/v1/auth/verify | PUBLIC | Verify | 200 Identity | consume proof and issue cookie | API-08 |
| logout | POST /api/v1/auth/logout | MEMBER | - | 200 Ack | revoke session | API-09 |
| me | GET /api/v1/me | MEMBER | - | 200 Identity | current session | API-10 |
| treasuries | GET /api/v1/treasuries | MEMBER | - | 200 TreasuryPage | memberships | API-11 |
| createTreasury | POST /api/v1/treasuries | ADMIN | CreateTreasury | 200 Prepared | initialize dedicated treasury | API-12 |
| treasury | GET /api/v1/treasuries/{treasuryId} | MEMBER | - | 200 Treasury | authority snapshot | API-13 |
| accounts | GET /api/v1/treasuries/{treasuryId}/accounts | MEMBER | - | 200 AccountBindingPage | verified bindings | API-14 |
| linkAccount | POST /api/v1/treasuries/{treasuryId}/accounts | ADMIN | Bind | 201 AccountBinding | consume proof of ownership | API-15 |
| balances | GET /api/v1/treasuries/{treasuryId}/balances | MEMBER | - | 200 BalancePage | final observations only | API-16 |
| policies | GET /api/v1/treasuries/{treasuryId}/policies | MEMBER | - | 200 PolicyVersionPage | version history | API-17 |
| createPolicy | POST /api/v1/treasuries/{treasuryId}/policies | ADMIN | NewPolicy | 201 PolicyVersion | insert draft | API-18 |
| policy | GET /api/v1/treasuries/{treasuryId}/policies/{policyId} | MEMBER | - | 200 PolicyVersion | immutable version | API-19 |
| simulate | POST /api/v1/treasuries/{treasuryId}/policies/{policyId}/simulate | HUMAN | QuoteRequest | 200 Decision | read-only predicates | API-20 |
| activate | POST /api/v1/treasuries/{treasuryId}/policies/{policyId}/activate | ADMIN | Confirm | 200 Prepared | next policy hash | API-21 |
| revokePolicy | POST /api/v1/treasuries/{treasuryId}/policies/{policyId}/revoke | ADMIN | Confirm | 200 Prepared | current policy hash | API-22 |
| delegations | GET /api/v1/treasuries/{treasuryId}/delegations | MEMBER | - | 200 DelegationPage | scoped grants | API-23 |
| delegate | POST /api/v1/treasuries/{treasuryId}/delegations | ADMIN | NewDelegation | 200 Prepared | bounded proposer | API-24 |
| revokeDelegation | POST /api/v1/treasuries/{treasuryId}/delegations/{delegationId}/revoke | ADMIN | Confirm | 200 Prepared | invalidate delegation | API-25 |
| quote | POST /api/v1/quotes | PROPOSER | QuoteRequest | 200 Quote | fresh provider simulation | API-26 |
| intents | GET /api/v1/treasuries/{treasuryId}/intents | MEMBER | - | 200 IntentPage | filter by status | API-27 |
| createIntent | POST /api/v1/treasuries/{treasuryId}/intents | PROPOSER | NewIntent | 201 Intent | bind unique digest to live quote | API-28 |
| intent | GET /api/v1/intents/{intentId} | MEMBER | - | 200 Intent | projection | API-29 |
| timeline | GET /api/v1/intents/{intentId}/timeline | MEMBER | - | 200 TransitionPage | ordered evidence | API-30 |
| evaluate | POST /api/v1/intents/{intentId}/evaluate | PROPOSER | Confirm | 200 Decision | record policy decision | API-31 |
| approve | POST /api/v1/intents/{intentId}/approvals | ADMIN | ApprovalRequest | 200 Prepared | approve or void exact digest | API-32 |
| prepare | POST /api/v1/intents/{intentId}/prepare | SIGNER | Prepare | 200 Prepared | simulate allowlisted phase and lease nonce | API-33 |
| submit | POST /api/v1/intents/{intentId}/submit | SIGNER | Submit | 202 Ack | register transaction hash for independent lookup | API-34 |
| cancel | POST /api/v1/intents/{intentId}/cancel | HUMAN | Reason | 202 Ack | record cancellation request and check invalidation | API-35 |
| receipt | GET /api/v1/intents/{intentId}/receipt | MEMBER | - | 200 Receipt | final matched movement | API-36 |
| recovery | GET /api/v1/intents/{intentId}/recovery | MEMBER | - | 200 Recovery | verified rights | API-37 |
| retry | POST /api/v1/intents/{intentId}/retry | BENEFICIARY | Confirm | 200 Prepared | next eligible attempt only | API-38 |
| reclaim | POST /api/v1/intents/{intentId}/reclaim | BENEFICIARY | Confirm | 200 Prepared | exact full claim | API-39 |
| ledger | GET /api/v1/treasuries/{treasuryId}/ledger | MEMBER | - | 200 LedgerEntryPage | posting pairs | API-40 |
| audit | GET /api/v1/treasuries/{treasuryId}/audit-events | HUMAN | - | 200 AuditEventPage | append-only evidence | API-41 |
| reports | GET /api/v1/treasuries/{treasuryId}/reports | HUMAN | - | 200 Report | consistent snapshot export | API-42 |
| proposals | GET /api/v1/treasuries/{treasuryId}/agent-proposals | MEMBER | - | 200 AgentProposalPage | bounded proposals | API-43 |
| propose | POST /api/v1/treasuries/{treasuryId}/agent-proposals | PLANNER | PlanRequest | 201 AgentProposal | target deficit recomputation | API-44 |
| webhooks | GET /api/v1/treasuries/{treasuryId}/webhooks | ADMIN | - | 200 WebhookSubscriptionPage | P only | API-45 |
| subscribe | POST /api/v1/treasuries/{treasuryId}/webhooks | ADMIN | NewHook | 201 WebhookSubscription | P only | API-46 |
| unsubscribe | DELETE /api/v1/treasuries/{treasuryId}/webhooks/{webhookId} | ADMIN | - | 200 Ack | P only | API-47 |
| pause | POST /api/v1/treasuries/{treasuryId}/pause | ADMIN | Confirm | 200 Prepared | stop new exposure | API-48 |
| resume | POST /api/v1/treasuries/{treasuryId}/resume | ADMIN | Confirm | 200 Prepared | restore valid policy | API-49 |
| unlink | DELETE /api/v1/treasuries/{treasuryId}/accounts/{accountId} | ADMIN | Reason | 200 Ack | require zero balance and no open exposure | API-50 |
| recordTransaction | POST /api/v1/preparations/{preparationId}/transactions | SIGNER | Submit | 202 Ack | register governance transaction for independent lookup | API-51 |
