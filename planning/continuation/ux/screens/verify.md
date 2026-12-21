# Verify a shared receipt

Route `/verify/[receiptId]` · Public entry, protected operations check session individually · J10. Implementation surface `apps/web/app/verify/[receiptId]/page.tsx`. Title “Verify a shared receipt | Orbitra”. Description “Disclosure scope, observation time, verification result, public chain warning.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Disclosure scope / Open shared receipt|Compact navigation / context / Disclosure scope|Menu / environment / Disclosure scope|
|Main table or article plus observation time → verification result → public chain warning in reading order|Full-width observation time → verification result → public chain warning with detail below|Labeled cards → observation time → verification result → public chain warning → inline action|

Fields in order — opaque ID, consented fields, claim scope, evidence age. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from versioned public content and permitted results under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Open shared receipt|public|verifyShare|UI-verify-01|
|Check local bundle|public|local:verify|UI-verify-02|
|Read verification limits|public|go:/security|UI-verify-03|
