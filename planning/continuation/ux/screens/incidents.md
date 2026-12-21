# Investigate exceptions

Route `/app/incidents` · Authenticated member scoped to object · J05, J09. Implementation surface `apps/web/app/app/incidents/page.tsx`. Title “Investigate exceptions | Orbitra”. Description “Queue, affected routes, facts, assignment, scope, repair and resume.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Queue / Refresh cases|Compact navigation / context / Queue|Menu / environment / Queue|
|Main table or article plus affected routes → facts → assignment → scope → repair and resume in reading order|Full-width affected routes → facts → assignment → scope → repair and resume with detail below|Labeled cards → affected routes → facts → assignment → scope → repair and resume → inline action|

Fields in order — owner, incident, elapsed time, cause, rule, route, evidence, reason. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Refresh cases|operator,guardian,treasury_admin,auditor|incidents|UI-incidents-01|
|Assign investigation|operator|assignIncident|UI-incidents-02|
|Pause route|guardian,treasury_admin|pauseRoute|UI-incidents-03|
|Resolve investigation|operator|resolveIncident|UI-incidents-04|
|Resume route|treasury_admin|resumeRoute|UI-incidents-05|
