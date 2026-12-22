# Inspect evidence and access

Route `/app/audit` · Authenticated member scoped to object · J10. Implementation surface `apps/web/app/app/audit/page.tsx`. Title “Inspect evidence and access | Orbitra”. Description “Scope and time filters, events, independent verification, consent.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Scope and time filters / Inspect audit trail|Compact navigation / context / Scope and time filters|Menu / environment / Scope and time filters|
|Main table or article plus events → independent verification → consent in reading order|Full-width events → independent verification → consent with detail below|Labeled cards → events → independent verification → consent → inline action|

Fields in order — actor, object, rule, version, event ID, consent, expiry. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Inspect audit trail|auditor,operator|audit|UI-audit-01|
|Export evidence|auditor,operator|reports|UI-audit-02|
|Verify local bundle|member|local:verify|UI-audit-03|
|Create redacted share|operator|createShare|UI-audit-04|
|Revoke share|operator|revokeShare|UI-audit-05|
