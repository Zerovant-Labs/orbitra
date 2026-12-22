# Testnet use only

Route `/terms` · Public entry, protected operations check session individually · J01. Implementation surface `apps/web/app/terms/page.tsx`. Title “Testnet use only | Orbitra”. Description “No real funds, risks, network resets, owner-reviewed disclosures.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / No real funds / Read privacy information|Compact navigation / context / No real funds|Menu / environment / No real funds|
|Main table or article plus risks → network resets → owner-reviewed disclosures in reading order|Full-width risks → network resets → owner-reviewed disclosures with detail below|Labeled cards → risks → network resets → owner-reviewed disclosures → inline action|

Fields in order — environment, terms revision. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from versioned public content and permitted results under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Read privacy information|public|go:/privacy|UI-terms-01|
