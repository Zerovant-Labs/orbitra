# Draft spending limits

Route `/app/policies/new` · Authenticated member scoped to object · J02. Implementation surface `apps/web/app/app/policies/new/page.tsx`. Title “Draft spending limits | Orbitra”. Description “Asset and destinations, amount and exposure caps, signers, simulation, review.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Asset and destinations / Save draft|Compact navigation / context / Asset and destinations|Menu / environment / Asset and destinations|
|Main table or article plus amount and exposure caps → signers → simulation → review in reading order|Full-width amount and exposure caps → signers → simulation → review with detail below|Labeled cards → amount and exposure caps → signers → simulation → review → inline action|

Fields in order — asset, routes, payees, actions, per intent, daily, lifetime, outstanding, fees, threshold, validity. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Save draft|treasury_admin|createPolicy|UI-new-policy-01|
|Test limits|member|simulate|UI-new-policy-02|
|Review versions|member|go:/app/policies|UI-new-policy-03|
