# Track payment and business outcome

Route `/app/transfers/[intentId]` · Authenticated member scoped to object · J03, J04, J05. Implementation surface `apps/web/app/app/transfers/[intentId]/page.tsx`. Title “Track payment and business outcome | Orbitra”. Description “Immutable terms, actor, authorization, source, message, funded action, legs and evidence.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Immutable terms / Refresh payment|Compact navigation / context / Immutable terms|Menu / environment / Immutable terms|
|Main table or article plus actor → authorization → source → message → funded action → legs and evidence in reading order|Full-width actor → authorization → source → message → funded action → legs and evidence with detail below|Labeled cards → actor → authorization → source → message → funded action → legs and evidence → inline action|

Fields in order — digest, policy, transaction, timestamp, finality, principal, outstanding, next check. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Refresh payment|member|intent|UI-transfer-detail-01|
|View timeline|member|timeline|UI-transfer-detail-02|
|Validate terms|member|evaluate|UI-transfer-detail-03|
|Prepare transaction|operator|prepare|UI-transfer-detail-04|
|Sign and submit|bound_signer|broadcastPreparation|UI-transfer-detail-05|
|Record wallet transaction|bound_signer|recordTransaction|UI-transfer-detail-06|
|Check original transaction|member|getPreparation|UI-transfer-detail-07|
|Cancel before dispatch|maker,operator|cancel|UI-transfer-detail-08|
|Inspect receipt|maker,operator,beneficiary,auditor,approver|verifiedReceipt|UI-transfer-detail-09|
|Open recovery|member|go:/app/recovery|UI-transfer-detail-10|
