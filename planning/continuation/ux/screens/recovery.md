# Resolve a funded claim

Route `/app/recovery` · Authenticated member scoped to object · J04, J05. Implementation surface `apps/web/app/app/recovery/page.tsx`. Title “Resolve a funded claim | Orbitra”. Description “Age and owner filters, eligibility, attempts, deadline, choice, simulation.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Age and owner filters / Check claim|Compact navigation / context / Age and owner filters|Menu / environment / Age and owner filters|
|Main table or article plus eligibility → attempts → deadline → choice → simulation in reading order|Full-width eligibility → attempts → deadline → choice → simulation with detail below|Labeled cards → eligibility → attempts → deadline → choice → simulation → inline action|

Fields in order — beneficiary, balance, fundedAt, state, lastAttempt, eligibleAt, fee payer. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Check claim|beneficiary,operator|recovery|UI-recovery-01|
|Prepare retry|beneficiary|retry|UI-recovery-02|
|Prepare beneficiary reclaim|beneficiary|reclaim|UI-recovery-03|
|Sign recovery|bound_signer|broadcastPreparation|UI-recovery-04|
|Inspect payment|member|go:/app/transfers/[intentId]|UI-recovery-05|
