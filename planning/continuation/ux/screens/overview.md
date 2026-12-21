# What needs your attention

Route `/app` · Authenticated member scoped to object · J01, J03. Implementation surface `apps/web/app/app/page.tsx`. Title “What needs your attention | Orbitra”. Description “Treasury context, balances by asset, pending approvals, aging exceptions.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Treasury context / View balances|Compact navigation / context / Treasury context|Menu / environment / Treasury context|
|Main table or article plus balances by asset → pending approvals → aging exceptions in reading order|Full-width balances by asset → pending approvals → aging exceptions with detail below|Labeled cards → balances by asset → pending approvals → aging exceptions → inline action|

Fields in order — asset, available, held, in flight, unresolved, as of. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|View balances|member|balances|UI-overview-01|
|Review approvals|member|go:/app/approvals|UI-overview-02|
|Investigate exceptions|member|go:/app/recovery|UI-overview-03|
|View ledger|member|go:/app/ledger|UI-overview-04|
