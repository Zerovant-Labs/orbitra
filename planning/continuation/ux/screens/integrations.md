# Check what each route supports

Route `/integrations` · Public entry, protected operations check session individually · J06. Implementation surface `apps/web/app/integrations/page.tsx`. Title “Check what each route supports | Orbitra”. Description “Direction filters, exact assets, fees, evidence, unsupported actions.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Direction filters / Filter directions|Compact navigation / context / Direction filters|Menu / environment / Direction filters|
|Main table or article plus exact assets → fees → evidence → unsupported actions in reading order|Full-width exact assets → fees → evidence → unsupported actions with detail below|Labeled cards → exact assets → fees → evidence → unsupported actions → inline action|

Fields in order — network, token address, decimals, operation, age. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from versioned public content and permitted results under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Filter directions|public|local:filter|UI-integrations-01|
|Inspect evidence|public|go:/demo|UI-integrations-02|
|View status|public|go:/status|UI-integrations-03|
