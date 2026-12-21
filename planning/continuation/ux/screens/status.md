# Service status

Route `/status` · Public entry, protected operations check session individually · J05. Implementation surface `apps/web/app/status/page.tsx`. Title “Service status | Orbitra”. Description “Environment, API, indexer, provider observations, incidents.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Environment / Refresh observations|Compact navigation / context / Environment|Menu / environment / Environment|
|Main table or article plus API → indexer → provider observations → incidents in reading order|Full-width API → indexer → provider observations → incidents with detail below|Labeled cards → API → indexer → provider observations → incidents → inline action|

Fields in order — service, recorded time, lag, last successful check. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from versioned public content and permitted results under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Refresh observations|public|health|UI-status-01|
|Check readiness|public|ready|UI-status-02|
|Inspect capabilities|public|capabilities|UI-status-03|
