# Verify account control

Route `/app/accounts` · Authenticated member scoped to object · J01. Implementation surface `apps/web/app/app/accounts/page.tsx`. Title “Verify account control | Orbitra”. Description “Connected wallets, network, role, proof, unlink restrictions.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Connected wallets / Refresh accounts|Compact navigation / context / Connected wallets|Menu / environment / Connected wallets|
|Main table or article plus network → role → proof → unlink restrictions in reading order|Full-width network → role → proof → unlink restrictions with detail below|Labeled cards → network → role → proof → unlink restrictions → inline action|

Fields in order — address, network, proof type, expiry, reserves. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Refresh accounts|member|accounts|UI-accounts-01|
|Request account proof|treasury_admin|linkAccountChallenge|UI-accounts-02|
|Verify account|public|verify|UI-accounts-03|
|Link account|treasury_admin|linkAccount|UI-accounts-04|
|Unlink account|treasury_admin|unlink|UI-accounts-05|
