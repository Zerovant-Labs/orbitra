# Review delegated proposals

Route `/app/agents` · Authenticated member scoped to object · J09. Implementation surface `apps/web/app/app/agents/page.tsx`. Title “Review delegated proposals | Orbitra”. Description “Actors, scope, limits, remaining, decisions, revocation.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Actors / Inspect delegations|Compact navigation / context / Actors|Menu / environment / Actors|
|Main table or article plus scope → limits → remaining → decisions → revocation in reading order|Full-width scope → limits → remaining → decisions → revocation with detail below|Labeled cards → scope → limits → remaining → decisions → revocation → inline action|

Fields in order — actor, grant ID, route, asset, allowance, expiry, proposal reason. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Inspect delegations|member|delegations|UI-agents-01|
|Request grant|treasury_admin|delegate|UI-agents-02|
|Revoke grant|treasury_admin|revokeDelegation|UI-agents-03|
|Create proposal|delegate,maker,operator|propose|UI-agents-04|
|View proposals|member|proposals|UI-agents-05|
