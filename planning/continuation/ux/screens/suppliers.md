# Verify supplier payout details

Route `/app/suppliers` · Authenticated member scoped to object · J03, J08. Implementation surface `apps/web/app/app/suppliers/page.tsx`. Title “Verify supplier payout details | Orbitra”. Description “Directory, owner, approved destinations, new version, independent proof.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Directory / Find supplier|Compact navigation / context / Directory|Menu / environment / Directory|
|Main table or article plus owner → approved destinations → new version → independent proof in reading order|Full-width owner → approved destinations → new version → independent proof with detail below|Labeled cards → owner → approved destinations → new version → independent proof → inline action|

Fields in order — supplier name, owner, asset, network, full address, revision, verification method, date. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Find supplier|maker,operator,auditor|suppliers|UI-suppliers-01|
|Add supplier|maker|createSupplier|UI-suppliers-02|
|Inspect versions|maker,operator,auditor|payees|UI-suppliers-03|
|Change destination|maker|revisePayee|UI-suppliers-04|
|Request ownership proof|operator|payeeChallenge|UI-suppliers-05|
|Verify destination|operator|verifyPayee|UI-suppliers-06|
|Open invoices|member|go:/app/invoices|UI-suppliers-07|
