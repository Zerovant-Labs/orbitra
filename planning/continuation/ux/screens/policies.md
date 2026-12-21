# Review enforced spending rules

Route `/app/policies` · Authenticated member scoped to object · J02. Implementation surface `apps/web/app/app/policies/page.tsx`. Title “Review enforced spending rules | Orbitra”. Description “Draft and active versions, diff, quorum, dependency effects.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Draft and active versions / Inspect version|Compact navigation / context / Draft and active versions|Menu / environment / Draft and active versions|
|Main table or article plus diff → quorum → dependency effects in reading order|Full-width diff → quorum → dependency effects with detail below|Labeled cards → diff → quorum → dependency effects → inline action|

Fields in order — version, authority, effective dates, limits, reservations. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Inspect version|member|policy|UI-policies-01|
|Create policy|member|go:/app/policies/new|UI-policies-02|
|Preview effects|member|simulate|UI-policies-03|
|Request activation|treasury_admin|activate|UI-policies-04|
|Revoke policy|treasury_admin|revokePolicy|UI-policies-05|
