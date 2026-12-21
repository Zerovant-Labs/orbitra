# Review the exact authorization

Route `/app/approvals` · Authenticated member scoped to object · J02, J03, J08. Implementation surface `apps/web/app/app/approvals/page.tsx`. Title “Review the exact authorization | Orbitra”. Description “Queue, before and after, signer duty, preview, confirmation.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Queue / Inspect intent|Compact navigation / context / Queue|Menu / environment / Queue|
|Main table or article plus before and after → signer duty → preview → confirmation in reading order|Full-width before and after → signer duty → preview → confirmation with detail below|Labeled cards → before and after → signer duty → preview → confirmation → inline action|

Fields in order — gross, fee ceilings, minimum, recipient, action, payload, digest, approvers, expiry. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Inspect intent|member|intent|UI-approvals-01|
|Recheck authority|member|evaluate|UI-approvals-02|
|Approve exact terms|approver|approve|UI-approvals-03|
|Reject with reason|approver|rejectIntent|UI-approvals-04|
