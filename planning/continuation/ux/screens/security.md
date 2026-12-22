# Know who can move funds

Route `/security` · Public entry, protected operations check session individually · J09. Implementation surface `apps/web/app/security/page.tsx`. Title “Know who can move funds | Orbitra”. Description “Authority boundaries, admin limitations, custody, recovery risks, disclosure.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Authority boundaries / Read limitations|Compact navigation / context / Authority boundaries|Menu / environment / Authority boundaries|
|Main table or article plus admin limitations → custody → recovery risks → disclosure in reading order|Full-width admin limitations → custody → recovery risks → disclosure with detail below|Labeled cards → admin limitations → custody → recovery risks → disclosure → inline action|

Fields in order — contract version, approval model, audit status. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from versioned public content and permitted results under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Read limitations|public|go:/docs|UI-security-01|
|Check status|public|go:/status|UI-security-02|
