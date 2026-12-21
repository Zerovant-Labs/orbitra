# Reconcile movements

Route `/app/ledger` · Authenticated member scoped to object · J03, J10. Implementation surface `apps/web/app/app/ledger/page.tsx`. Title “Reconcile movements | Orbitra”. Description “Per-asset totals, journal, discrepancies, report cutoff.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Per-asset totals / Refresh ledger|Compact navigation / context / Per-asset totals|Menu / environment / Per-asset totals|
|Main table or article plus journal → discrepancies → report cutoff in reading order|Full-width journal → discrepancies → report cutoff with detail below|Labeled cards → journal → discrepancies → report cutoff → inline action|

Fields in order — debit, credit, fee, gross, net, balance, leg, evidence. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Refresh ledger|auditor,operator|ledger|UI-ledger-01|
|Export snapshot|auditor,operator|reports|UI-ledger-02|
|Investigate|member|go:/app/incidents|UI-ledger-03|
