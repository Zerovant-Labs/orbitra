# Follow the money after dispatch

Route `/how-it-works` · Public entry, protected operations check session individually · J04. Implementation surface `apps/web/app/how-it-works/page.tsx`. Title “Follow the money after dispatch | Orbitra”. Description “Intent, approvals, receipt, action, beneficiary rights, limitations.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Intent / Inspect a failure|Compact navigation / context / Intent|Menu / environment / Intent|
|Main table or article plus approvals → receipt → action → beneficiary rights → limitations in reading order|Full-width approvals → receipt → action → beneficiary rights → limitations with detail below|Labeled cards → approvals → receipt → action → beneficiary rights → limitations → inline action|

Fields in order — actor, event, amount, finality. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from versioned public content and permitted results under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Inspect a failure|public|go:/demo|UI-how-01|
|Check supported directions|public|go:/integrations|UI-how-02|
