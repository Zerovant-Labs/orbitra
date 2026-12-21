# Investigate a settlement failure

Route `/demo` · Public entry, protected operations check session individually · J04, J05, J07. Implementation surface `apps/web/app/demo/page.tsx`. Title “Investigate a settlement failure | Orbitra”. Description “Lab badge, scenario, role, timeline, outcomes, reset.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Lab badge / Choose scenario|Compact navigation / context / Lab badge|Menu / environment / Lab badge|
|Main table or article plus scenario → role → timeline → outcomes → reset in reading order|Full-width scenario → role → timeline → outcomes → reset with detail below|Labeled cards → scenario → role → timeline → outcomes → reset → inline action|

Fields in order — mode, synthetic leg, clock, expected result, evidence class. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from versioned public content and permitted results under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Choose scenario|public|local:scenario|UI-demo-01|
|Switch simulated role|public|local:role|UI-demo-02|
|Advance one step|public|local:step|UI-demo-03|
|Replay historical evidence|public|local:history|UI-demo-04|
|Reset Lab|public|local:reset|UI-demo-05|
