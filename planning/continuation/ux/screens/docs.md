# Orbitra documentation

Route `/docs/[[...slug]]` · Public entry, protected operations check session individually · J10. Implementation surface `apps/web/app/docs/[[...slug]]/page.tsx`. Title “Orbitra documentation | Orbitra”. Description “Search, breadcrumbs, revision, article, previous and next articles.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Search / Search docs|Compact navigation / context / Search|Menu / environment / Search|
|Main table or article plus breadcrumbs → revision → article → previous and next articles in reading order|Full-width breadcrumbs → revision → article → previous and next articles with detail below|Labeled cards → breadcrumbs → revision → article → previous and next articles → inline action|

Fields in order — version, topic, code, related proofs. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from versioned public content and permitted results under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Search docs|public|local:search|UI-docs-01|
|Copy command|public|local:copy|UI-docs-02|
|Next article|public|local:next|UI-docs-03|
