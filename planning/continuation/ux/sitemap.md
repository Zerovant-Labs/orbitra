# Route index

Public navigation — Product, How it works, Integrations, Developers, Docs, Security, Open testnet app. Footer — demo, status, about, privacy, terms and the repository. Retain metadata routes for robots, sitemap and icon. Private URLs are excluded from indexing.

Application — Overview, Payments (suppliers, invoices, transfers, approvals), Controls (accounts, treasuries, policies, agents, settings), Operations (recovery, ledger, audit, incidents). Treasury selector precedes all mutations. No empty expansion tabs. Include overflow in the labeled menu. Detail IDs are scoped by the server on reload.

|Surface|Screen contract|Page|
|---|---|---|
|/|[Move capital across chains. Verify what happened.](screens/home.md)|`apps/web/app/page.tsx`|
|/product|[One treasury. Multiple chains.](screens/product.md)|`apps/web/app/product/page.tsx`|
|/how-it-works|[Follow the money after dispatch](screens/how.md)|`apps/web/app/how-it-works/page.tsx`|
|/integrations|[Check what each route supports](screens/integrations.md)|`apps/web/app/integrations/page.tsx`|
|/security|[Know who can move funds](screens/security.md)|`apps/web/app/security/page.tsx`|
|/developers|[Build and verify a payment](screens/developers.md)|`apps/web/app/developers/page.tsx`|
|/demo|[Investigate a settlement failure](screens/demo.md)|`apps/web/app/demo/page.tsx`|
|/status|[Service status](screens/status.md)|`apps/web/app/status/page.tsx`|
|/docs/[[...slug]]|[Orbitra documentation](screens/docs.md)|`apps/web/app/docs/[[...slug]]/page.tsx`|
|/about|[About Orbitra](screens/about.md)|`apps/web/app/about/page.tsx`|
|/privacy|[What the testnet records](screens/privacy.md)|`apps/web/app/privacy/page.tsx`|
|/terms|[Testnet use only](screens/terms.md)|`apps/web/app/terms/page.tsx`|
|/404 (not-found)|[We could not find that page](screens/not-found.md)|`apps/web/app/not-found.tsx`|
|error boundary|[This view could not load](screens/error.md)|`apps/web/app/error.tsx`|
|/app|[What needs your attention](screens/overview.md)|`apps/web/app/app/page.tsx`|
|/app/onboarding|[Connect and verify a wallet](screens/onboarding.md)|`apps/web/app/app/onboarding/page.tsx`|
|/app/treasuries|[Select or create a treasury](screens/treasuries.md)|`apps/web/app/app/treasuries/page.tsx`|
|/app/accounts|[Verify account control](screens/accounts.md)|`apps/web/app/app/accounts/page.tsx`|
|/app/policies|[Review enforced spending rules](screens/policies.md)|`apps/web/app/app/policies/page.tsx`|
|/app/policies/new|[Draft spending limits](screens/new-policy.md)|`apps/web/app/app/policies/new/page.tsx`|
|/app/agents|[Review delegated proposals](screens/agents.md)|`apps/web/app/app/agents/page.tsx`|
|/app/transfers|[Find a payment](screens/transfers.md)|`apps/web/app/app/transfers/page.tsx`|
|/app/transfers/new|[Review a new payment](screens/transfer-form.md)|`apps/web/app/app/transfers/new/page.tsx`|
|/app/transfers/[intentId]|[Track payment and business outcome](screens/transfer-detail.md)|`apps/web/app/app/transfers/[intentId]/page.tsx`|
|/app/approvals|[Review the exact authorization](screens/approvals.md)|`apps/web/app/app/approvals/page.tsx`|
|/app/recovery|[Resolve a funded claim](screens/recovery.md)|`apps/web/app/app/recovery/page.tsx`|
|/app/ledger|[Reconcile movements](screens/ledger.md)|`apps/web/app/app/ledger/page.tsx`|
|/app/audit|[Inspect evidence and access](screens/audit.md)|`apps/web/app/app/audit/page.tsx`|
|/app/settings|[Manage access and controls](screens/settings.md)|`apps/web/app/app/settings/page.tsx`|
|/app/suppliers|[Verify supplier payout details](screens/suppliers.md)|`apps/web/app/app/suppliers/page.tsx`|
|/app/invoices|[Review what remains owed](screens/invoices.md)|`apps/web/app/app/invoices/page.tsx`|
|/app/incidents|[Investigate exceptions](screens/incidents.md)|`apps/web/app/app/incidents/page.tsx`|
|/verify/[receiptId]|[Verify a shared receipt](screens/verify.md)|`apps/web/app/verify/[receiptId]/page.tsx`|

## Non-page routes

/api/v1/[...path] proxies approved GET/POST/DELETE only, no arbitrary destination, preserve CSRF, identity, error and pagination. /api/runtime returns sanitized configuration and session presence only. /healthz liveness and /readyz dependency readiness never expose secrets. Test method denial, invalid path, missing upstream, expired session and upstream outage. Four handlers, 27 existing page entries, two fallback components and four new pages.
