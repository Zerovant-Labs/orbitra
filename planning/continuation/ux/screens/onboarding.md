# Connect and verify a wallet

Route `/app/onboarding` · Public entry, protected operations check session individually · J01. Implementation surface `apps/web/app/app/onboarding/page.tsx`. Title “Connect and verify a wallet | Orbitra”. Description “Environment, wallet discovery, network, proof, organization and invite.” Audience follows the actor column. Apply design-system.md state copy, component contracts and privacy rules. Each test below inherits the complete state suite.

|Desktop 1024–1440|Tablet 768|Mobile 360–390|
|---|---|---|
|Navigation / environment / Environment / Connect wallet|Compact navigation / context / Environment|Menu / environment / Environment|
|Main table or article plus wallet discovery → network → proof → organization and invite in reading order|Full-width wallet discovery → network → proof → organization and invite with detail below|Labeled cards → wallet discovery → network → proof → organization and invite → inline action|

Fields in order — wallet, origin, network, nonce, expiry, organization. Use the corresponding operation schemas and field dictionary. Render full values at review. Load from authorized server snapshots under the route key. Follow listed order for keyboard traversal after the heading. Never announce a success before its required evidence.

|Control text|Actor|Operation or local destination|Browser test|
|---|---|---|---|
|Connect wallet|public|local:wallet|UI-onboarding-01|
|Request sign-in|public|challenge|UI-onboarding-02|
|Sign in|public|verify|UI-onboarding-03|
|Start registration|public|registerChallenge|UI-onboarding-04|
|Create organization|public|registerVerify|UI-onboarding-05|
|Check invitation|public|inviteChallenge|UI-onboarding-06|
|Accept invitation|public|inviteAccept|UI-onboarding-07|
|Select organization|member|selectOrganization|UI-onboarding-08|
|Continue to treasury|public|go:/app/treasuries|UI-onboarding-09|
