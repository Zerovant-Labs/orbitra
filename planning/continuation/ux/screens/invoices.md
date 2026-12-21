# Review what remains owed

Route `/app/invoices` · Authenticated member scoped to object · J03, J08. Implementation surface `apps/web/app/app/invoices/page.tsx`. Title “Review what remains owed | Orbitra”. Description “Supplier, due date, private document, duplicate check, allocations, finance queue.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Supplier / Find invoice|Compact navigation / context / Supplier|Menu / environment / Supplier|
|Main table or article plus due date → private document → duplicate check → allocations → finance queue in reading order|Full-width due date → private document → duplicate check → allocations → finance queue with detail below|Labeled cards → due date → private document → duplicate check → allocations → finance queue → inline action|

Fields in order — invoice number, amount, currency, dueAt, attachment, accepted net, remainder, decision, reason. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Find invoice|maker,operator,approver,auditor|invoices|UI-invoices-01|
|Upload private PDF|maker|uploadAttachment|UI-invoices-02|
|Inspect attachment|maker,operator|downloadAttachment|UI-invoices-03|
|Create invoice|maker|createInvoice|UI-invoices-04|
|Check CSV|maker|importInvoices|UI-invoices-05|
|Start payment|member|go:/app/transfers/new|UI-invoices-06|
|Accept verified net|operator|decideInvoice|UI-invoices-07|
|Dispute evidence|operator|decideInvoice|UI-invoices-08|
|Resolve dispute|operator|decideInvoice|UI-invoices-09|
|Close reconciled invoice|operator|decideInvoice|UI-invoices-10|
