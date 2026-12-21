# Find a payment

Route `/app/transfers` · Authenticated member scoped to object · J03, J05. Implementation surface `apps/web/app/app/transfers/page.tsx`. Title “Find a payment | Orbitra”. Description “Saved filters, invoice or transaction search, paginated results.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Saved filters / Find payments|Compact navigation / context / Saved filters|Menu / environment / Saved filters|
|Main table or article plus invoice or transaction search → paginated results in reading order|Full-width invoice or transaction search → paginated results with detail below|Labeled cards → invoice or transaction search → paginated results → inline action|

Fields in order — invoice, intent, transaction, stage, amount, age. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Find payments|member|intents|UI-transfers-01|
|Save filter|member|local:save|UI-transfers-02|
|Open payment|member|go:/app/transfers/[intentId]|UI-transfers-03|
|New payment|member|go:/app/transfers/new|UI-transfers-04|
