# Manage access and controls

Route `/app/settings` · Authenticated member scoped to object · J01, J09. Implementation surface `apps/web/app/app/settings/page.tsx`. Title “Manage access and controls | Orbitra”. Description “Members, invitations, authority changes, emergency controls, logout.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Members / View members|Compact navigation / context / Members|Menu / environment / Members|
|Main table or article plus invitations → authority changes → emergency controls → logout in reading order|Full-width invitations → authority changes → emergency controls → logout with detail below|Labeled cards → invitations → authority changes → emergency controls → logout → inline action|

Fields in order — member, scope, role, expiration, reason, effective version. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|View members|owner|listOrgMembers|UI-settings-01|
|View invitations|owner|listOrgInvitations|UI-settings-02|
|Invite member|owner|createOrgInvitation|UI-settings-03|
|Revoke invitation|owner|revokeOrgInvitation|UI-settings-04|
|Pause treasury|treasury_admin|pause|UI-settings-05|
|Resume treasury|treasury_admin|resume|UI-settings-06|
|Sign out|member|logout|UI-settings-07|
