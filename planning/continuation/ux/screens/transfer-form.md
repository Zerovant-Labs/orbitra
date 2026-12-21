# Review a new payment

Route `/app/transfers/new` · Authenticated member scoped to object · J03, J06, J07. Implementation surface `apps/web/app/app/transfers/new/page.tsx`. Title “Review a new payment | Orbitra”. Description “Treasury, obligation, verified payee, directional route, quote, risk, authorization.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Treasury / Check routes|Compact navigation / context / Treasury|Menu / environment / Treasury|
|Main table or article plus obligation → verified payee → directional route → quote → risk → authorization in reading order|Full-width obligation → verified payee → directional route → quote → risk → authorization with detail below|Labeled cards → obligation → verified payee → directional route → quote → risk → authorization → inline action|

Fields in order — asset, destination, gross, minimum, fees, gas, age, expiry, action, recovery. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Check routes|public|routes|UI-transfer-form-01|
|Request quote|delegate,maker,operator|quote|UI-transfer-form-02|
|Save payment plan|maker|createPlan|UI-transfer-form-03|
|Simulate plan|maker,approver,operator|evaluatePlan|UI-transfer-form-04|
|Request approvals|maker|bindPlan|UI-transfer-form-05|
|Review pending approvals|member|go:/app/approvals|UI-transfer-form-06|
