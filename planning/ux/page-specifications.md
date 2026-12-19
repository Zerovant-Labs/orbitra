# Page contracts
Every title and description comes from sitemap.yaml. Use canonical HTTPS origin from approved config plus route without query. Public indexable pages only, account pages and errors noindex. One original 1200×630 wordmark preview. Header order Orbitra, Product, How it works, Integrations, Developers, Docs, Security, Launch testnet app. Footer groups Product, Developers, Transparency and Zerovant Labs with demo, status, about, privacy, terms, release evidence and verified repo/security links. Header also holds search (Cmd/Ctrl+K) and the theme dial; below 1000px a menu dialog holds the links. The preloader (C13) covers every full load. Hide absent external destinations and show evidence unavailable. Use accessible collapsing navigation with focus return.

Wireframe for each ordered list below — desktop 12 columns with 3-column navigation, 6-column primary section stack and 3-column context, public hero spans 12. Tablet 8 columns with menu above and context after primary. Mobile 4 columns with single stacked regions, summary before actions and expandable labeled rows. Public audience P06 and P04. Private controls require the operation permission in OpenAPI. Deep links revalidate session and treasury, preserve same-origin return path, suppress data before membership check and clear caches on switch.

Use keys [environment,org,treasury,screenId,operationId,parameters]. Each GET maps to the listed SDK method. Read pages on entry and manual refresh, balances/status every 30s, intent polling per sdk.md. No optimistic financial changes. On each mutation validate all request fields, fee units, addresses, role and freshness against API schemas, show exact confirmation and re-fetch on authoritative proof. New policy form follows Rules field order inside the listed regions, approve=false for Reject. Each Prepared result opens the shared wallet review. Broadcast only after consent, then submit for intent-bound transactions or recordTransaction for governance. Return to the triggering view with pending banner. Resolve intent ID from createIntent and navigate to detail after evaluation. Public demo uses sanitized signed release index, no anonymous treasury access. Export every reports page from one snapshot into UTF-8 JSON. No arbitrary redirect or explorer HTML.

## UI-01 · /

**One treasury. Multiple chains. Verify every outcome.** — Set your spending limits once. Orbitra moves funds between Stellar and Ethereum Sepolia, then confirms what happened on the other side.

Audience and access — public. Ordered regions — Environment notice / Hero / Figures / Rail marquee / Problem / Process / Policy / Routes / Recovery / Teams / Proof / Build. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06; hero C14, notice C15.

| Control | Target | Result |
|---|---|---|
| Launch testnet app | /app | navigate |
| Explore the docs | /docs | navigate |

Data and interaction contracts — routes, capabilities. Use query prefix UI-01 and test BROWSER-UI-01.

## UI-02 · /product

**One treasury. Multiple chains.** — See balances, approve proposals and reconcile each outcome.

Audience and access — public. Ordered regions — Treasury / Limits / Fees / Execution / Claims. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06.

| Control | Target | Result |
|---|---|---|
| See the workflow | /how-it-works | navigate |

Data and interaction contracts — routes. Use query prefix UI-02 and test BROWSER-UI-02.

## UI-03 · /how-it-works

**Follow a transfer** — A signature starts a process. Final records show where it ended.

Audience and access — public. Ordered regions — Authorize / Send / Receive / Deposit / Resolve. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06.

| Control | Target | Result |
|---|---|---|
| View testnet evidence | /demo | navigate |

Data and interaction contracts — capabilities. Use query prefix UI-03 and test BROWSER-UI-03.

## UI-04 · /integrations

**Supported routes** — Check the asset, direction and evidence before you send.

Audience and access — public. Ordered regions — Network filter / Route matrix / Provider trust / References. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06.

| Control | Target | Result |
|---|---|---|
| Filter network | local | local only |
| Inspect proof | /demo | navigate |

Data and interaction contracts — routes, networks, assets. Use query prefix UI-04 and test BROWSER-UI-04.

## UI-05 · /security

**Who can move funds?** — Wallet owners sign. Contracts check treasury permissions. Recovery depends on the route.

Audience and access — public. Ordered regions — Authority / Vault risks / Provider risk / No audit / Report privately. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06.

| Control | Target | Result |
|---|---|---|
| Read the trust model | /docs/security/trust-model | navigate |

Data and interaction contracts — capabilities. Use query prefix UI-05 and test BROWSER-UI-05.

## UI-06 · /developers

**Build with Orbitra** — Request a quote, prepare a transfer and inspect its receipt with the SDK.

Audience and access — public. Ordered regions — Quickstart / API / Events / Examples / Source. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C11.

| Control | Target | Result |
|---|---|---|
| Open API reference | /docs/developers/api-reference | navigate |

Data and interaction contracts — capabilities. Use query prefix UI-06 and test BROWSER-UI-06.

## UI-07 · /demo

**Inspect a testnet settlement** — Follow a recorded transaction from approval through final receipt.

Audience and access — public. Ordered regions — Environment / Verified hashes / Action / Reclaim / Replay guide. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C09.

| Control | Target | Result |
|---|---|---|
| View release evidence | /docs/reference/release-evidence | navigate |

Data and interaction contracts — routes. Use query prefix UI-07 and test BROWSER-UI-07.

## UI-08 · /status

**Service status** — Each result includes its last observation. Unknown means we lack recent evidence.

Audience and access — public. Ordered regions — API / Indexing / Route availability / Incident notes. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06.

| Control | Target | Result |
|---|---|---|
| Refresh | local | local only |

Data and interaction contracts — health, ready, routes. Use query prefix UI-08 and test BROWSER-UI-08.

## UI-09 · /docs

**Orbitra documentation** — Learn how authorization, delivery and recovery work on testnet.

Audience and access — public. Ordered regions — Search / Quickstart / Concepts / Integrations / Operators. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C11.

| Control | Target | Result |
|---|---|---|
| Start building | /docs/getting-started/quickstart | navigate |

Data and interaction contracts — capabilities. Use query prefix UI-09 and test BROWSER-UI-09.

## UI-10 · /about

**About Orbitra** — Zerovant Labs built Orbitra for Stellar Hacks Full Orbit. The project is independent.

Audience and access — public. Ordered regions — Purpose / Contributors / Attribution. Tree — C01 → C02 → C03 per region → C07, C10.

| Control | Target | Result |
|---|---|---|
| Explore the product | /product | navigate |

Data and interaction contracts — approved static content. Use query prefix UI-10 and test BROWSER-UI-10.

## UI-11 · /privacy

**Prototype privacy** — We process wallet addresses and transaction references to reconcile testnet activity.

Audience and access — public. Ordered regions — Data / Retention / Public chains / Contact. Tree — C01 → C02 → C03 per region → C07, C10.

| Control | Target | Result |
|---|---|---|
| Review security | /security | navigate |

Data and interaction contracts — approved static content. Use query prefix UI-11 and test BROWSER-UI-11.

## UI-12 · /terms

**Testnet terms** — Use test tokens only. Transfers may be irreversible. This prototype has no independent audit.

Audience and access — public. Ordered regions — Eligibility / Risks / Third parties / Contact. Tree — C01 → C02 → C03 per region → C07, C10.

| Control | Target | Result |
|---|---|---|
| Read limitations | /docs/security/limitations | navigate |

Data and interaction contracts — approved static content. Use query prefix UI-12 and test BROWSER-UI-12.

## UI-13 · /404

**Page unavailable** — Check the address or return to Orbitra.

Audience and access — public. Ordered regions — Navigation / Help. Tree — C01 → C02 → C03 per region → C07, C10.

| Control | Target | Result |
|---|---|---|
| Return home | / | navigate |

Data and interaction contracts — approved static content. Use query prefix UI-13 and test BROWSER-UI-13.

## UI-14 · /app

**Treasury overview** — Review available funds, commitments and exceptions by asset.

Audience and access — wallet challenge allowed. Ordered regions — Treasury / Freshness / Balances / Approvals / Exceptions / Recent. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08, C12.

| Control | Target | Result |
|---|---|---|
| Get started | /app/onboarding | navigate |
| New transfer | /app/transfers/new | navigate |

Data and interaction contracts — me, treasuries, balances, intents. Use query prefix UI-14 and test BROWSER-UI-14.

## UI-15 · /app/onboarding

**Set up your treasury** — Connect a testnet wallet and verify its permissions.

Audience and access — wallet challenge allowed. Ordered regions — Connect / Network / Create / Bind / Fund / Policy. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08.

| Control | Target | Result |
|---|---|---|
| Connect wallet | challenge | 200 Challenge |
| Verify wallet | verify | 200 Identity |
| Create treasury | createTreasury | 200 Prepared |
| Link account | linkAccount | 201 AccountBinding |
| Set policy | /app/policies/new | navigate |

Data and interaction contracts — challenge, verify, me, createTreasury, linkAccount, recordTransaction. Use query prefix UI-15 and test BROWSER-UI-15.

## UI-16 · /app/treasuries

**Treasuries** — Select one treasury to view its accounts and policies.

Audience and access — authenticated membership. Ordered regions — Environment / Roles / Treasury list. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08.

| Control | Target | Result |
|---|---|---|
| Switch treasury | local | local only |
| Create treasury | /app/onboarding | navigate |

Data and interaction contracts — treasuries, treasury. Use query prefix UI-16 and test BROWSER-UI-16.

## UI-17 · /app/accounts

**Accounts** — Check account control and the age of each balance.

Audience and access — authenticated membership. Ordered regions — Bindings / Signing capability / Observations. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08.

| Control | Target | Result |
|---|---|---|
| Link account | linkAccount | 201 AccountBinding |
| Unlink account | unlink | 200 Ack |

Data and interaction contracts — accounts, balances, linkAccount, unlink, recordTransaction. Use query prefix UI-17 and test BROWSER-UI-17.

## UI-18 · /app/policies

**Spending policies** — Review version history before changing a spending limit.

Audience and access — authenticated membership. Ordered regions — Active / Drafts / Details / Limits / Simulation / Approval. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08.

| Control | Target | Result |
|---|---|---|
| New policy | /app/policies/new | navigate |
| Simulate | simulate | 200 Decision |
| Activate | activate | 200 Prepared |
| Revoke | revokePolicy | 200 Prepared |

Data and interaction contracts — policies, policy, simulate, activate, revokePolicy, recordTransaction. Use query prefix UI-18 and test BROWSER-UI-18.

## UI-19 · /app/policies/new

**New policy** — Choose one asset and set limits in its native units.

Audience and access — authenticated membership. Ordered regions — Asset / Beneficiaries / Routes / Caps / Approvers / Dates / Review. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08.

| Control | Target | Result |
|---|---|---|
| Save draft | createPolicy | 201 PolicyVersion |
| Review policy | /app/policies | navigate |

Data and interaction contracts — assets, routes, createPolicy, simulate. Use query prefix UI-19 and test BROWSER-UI-19.

## UI-20 · /app/agents

**Agent proposals** — Agents can propose transfers. A human must approve them.

Audience and access — authenticated membership. Ordered regions — Manual trigger / Grant / Targets / Cost / Explanation / Revoke. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08.

| Control | Target | Result |
|---|---|---|
| Grant proposal access | delegate | 200 Prepared |
| Generate proposal | propose | 201 AgentProposal |
| Revoke access | revokeDelegation | 200 Prepared |
| Review transfer | /app/transfers/new | navigate |

Data and interaction contracts — delegations, delegate, revokeDelegation, propose, proposals, recordTransaction. Use query prefix UI-20 and test BROWSER-UI-20.

## UI-21 · /app/transfers

**Transfers** — Find an intent by ID or filter by status.

Audience and access — authenticated membership. Ordered regions — Status / Search / Activity / Pagination. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08.

| Control | Target | Result |
|---|---|---|
| Find transfer | intent | 200 Intent |
| Next page | intents | 200 IntentPage |
| New transfer | /app/transfers/new | navigate |

Data and interaction contracts — intents, intent. Use query prefix UI-21 and test BROWSER-UI-21.

## UI-22 · /app/transfers/new

**New transfer** — Check the route, beneficiary, fee ceiling and minimum receipt.

Audience and access — authenticated membership. Ordered regions — Source / Asset / Direction / Amount / Action / Quote / Policy / Approval. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08.

| Control | Target | Result |
|---|---|---|
| Get quote | quote | 200 Quote |
| Create intent | createIntent | 201 Intent |
| Check policy | evaluate | 200 Decision |

Data and interaction contracts — accounts, routes, assets, policies, quote, createIntent, evaluate. Use query prefix UI-22 and test BROWSER-UI-22.

## UI-23 · /app/transfers/[intentId]

**Transfer details** — Follow source finality, receipt and destination action separately.

Audience and access — authenticated membership. Ordered regions — Amount / Authority / Timeline / Proof / Action / Receipt. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08, C09.

| Control | Target | Result |
|---|---|---|
| Prepare transaction | prepare | 200 Prepared |
| Submit reference | submit | 202 Ack |
| Cancel intent | cancel | 202 Ack |
| View recovery | /app/recovery | navigate |

Data and interaction contracts — intent, timeline, prepare, submit, cancel, receipt, recovery. Use query prefix UI-23 and test BROWSER-UI-23.

## UI-24 · /app/approvals

**Approvals** — Confirm the exact effect and expiry of each request.

Audience and access — authenticated membership. Ordered regions — Pending / Policy digest / Signer / Decision / History. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08.

| Control | Target | Result |
|---|---|---|
| Approve | approve | 200 Prepared |
| Reject | approve | 200 Prepared |

Data and interaction contracts — intents, intent, approve, submit. Use query prefix UI-24 and test BROWSER-UI-24.

## UI-25 · /app/recovery

**Recovery** — Only a funded claim can be reclaimed. The original bridge transfer stays final.

Audience and access — authenticated membership. Ordered regions — Eligible claims / Amount / Beneficiary / Exceptions / History. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08, C09.

| Control | Target | Result |
|---|---|---|
| Retry deposit | retry | 200 Prepared |
| Reclaim funds | reclaim | 200 Prepared |

Data and interaction contracts — intents, recovery, retry, reclaim, submit. Use query prefix UI-25 and test BROWSER-UI-25.

## UI-26 · /app/ledger

**Reconciliation** — Compare actual movements and fees in each asset.

Audience and access — authenticated membership. Ordered regions — Asset / Totals / Entries / Discrepancies / Export. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08.

| Control | Target | Result |
|---|---|---|
| Download report | reports | 200 Report |

Data and interaction contracts — ledger, reports. Use query prefix UI-26 and test BROWSER-UI-26.

## UI-27 · /app/audit

**Audit history** — Inspect who authorized each change and which evidence supports it.

Audience and access — authenticated membership. Ordered regions — Actor / Time / Version / Trace / Export. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08.

| Control | Target | Result |
|---|---|---|
| Download audit | reports | 200 Report |

Data and interaction contracts — audit, reports. Use query prefix UI-27 and test BROWSER-UI-27.

## UI-28 · /app/settings

**Settings** — Review session security and treasury controls.

Audience and access — authenticated membership. Ordered regions — Identity / Theme / Pause / Session. Tree — C01 → C02 → C03 per region → C07, C10, C04, C06, C05, C08.

| Control | Target | Result |
|---|---|---|
| Change theme | local | local only |
| Pause transfers | pause | 200 Prepared |
| Resume transfers | resume | 200 Prepared |
| Sign out | logout | 200 Ack |

Data and interaction contracts — me, treasury, pause, resume, recordTransaction, logout. Use query prefix UI-28 and test BROWSER-UI-28.
