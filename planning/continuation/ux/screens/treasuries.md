# Select or create a treasury

Route `/app/treasuries` · Authenticated member scoped to object · J01, J06. Implementation surface `apps/web/app/app/treasuries/page.tsx`. Title “Select or create a treasury | Orbitra”. Description “Selector, contract and signers, spendability, assisted funding.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Selector / Select treasury|Compact navigation / context / Selector|Menu / environment / Selector|
|Main table or article plus contract and signers → spendability → assisted funding in reading order|Full-width contract and signers → spendability → assisted funding with detail below|Labeled cards → contract and signers → spendability → assisted funding → inline action|

Fields in order — name, contract, admins, source EOA, quote, fee cap, amount, expiry. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Select treasury|member|treasuries|UI-treasuries-01|
|Create treasury|treasury_admin|createTreasury|UI-treasuries-02|
|Prepare funding|treasury_admin|prepareFunding|UI-treasuries-03|
|Sign and submit|bound_signer|broadcastPreparation|UI-treasuries-04|
|Check deployment|member|getPreparation|UI-treasuries-05|
|Link account|member|go:/app/accounts|UI-treasuries-06|
