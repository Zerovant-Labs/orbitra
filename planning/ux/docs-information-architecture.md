# Public documentation
Only these Markdown sources under docs/ are canonical. Render through /docs/[[...slug]], never execute embedded code, sanitize links and markup. Show testnet and API version, sidebar order below, breadcrumbs, previous/next, copy code, local title/body search and canonical metadata. Route index.md maps to /docs. Generated fragments import schema or manifest by checksum. Each page explains prerequisites, worked example, expected result, failure path and related evidence. Verify code blocks on the pinned toolchain and omit publication links until verified.

| Source | Route | Content authority |
|---|---|---|
| docs/index.md | /docs | reviewed planning specification |
| docs/getting-started/overview.md | /docs/getting-started/overview | reviewed planning specification |
| docs/getting-started/quickstart.md | /docs/getting-started/quickstart | reviewed planning specification |
| docs/getting-started/testnet-setup.md | /docs/getting-started/testnet-setup | reviewed planning specification |
| docs/concepts/treasury.md | /docs/concepts/treasury | reviewed planning specification |
| docs/concepts/policies.md | /docs/concepts/policies | reviewed planning specification |
| docs/concepts/agents-and-authorization.md | /docs/concepts/agents-and-authorization | reviewed planning specification |
| docs/concepts/intent-lifecycle.md | /docs/concepts/intent-lifecycle | reviewed planning specification |
| docs/concepts/settlement-and-recovery.md | /docs/concepts/settlement-and-recovery | reviewed planning specification |
| docs/concepts/money-fees-and-finality.md | /docs/concepts/money-fees-and-finality | reviewed planning specification |
| docs/integrations/overview.md | /docs/integrations/overview | reviewed planning specification |
| docs/integrations/cctp.md | /docs/integrations/cctp | reviewed planning specification |
| docs/integrations/layerzero.md | /docs/integrations/layerzero | reviewed planning specification |
| docs/integrations/axelar.md | /docs/integrations/axelar | reviewed planning specification |
| docs/integrations/wallets.md | /docs/integrations/wallets | reviewed planning specification |
| docs/developers/api-reference.md | /docs/developers/api-reference | OpenAPI, SDK and errors |
| docs/developers/sdk.md | /docs/developers/sdk | OpenAPI, SDK and errors |
| docs/developers/events-webhooks.md | /docs/developers/events-webhooks | OpenAPI, SDK and errors |
| docs/developers/errors.md | /docs/developers/errors | OpenAPI, SDK and errors |
| docs/developers/examples.md | /docs/developers/examples | OpenAPI, SDK and errors |
| docs/operators/local-development.md | /docs/operators/local-development | operator-approved public runbook |
| docs/operators/deployment.md | /docs/operators/deployment | operator-approved public runbook |
| docs/operators/monitoring-and-recovery.md | /docs/operators/monitoring-and-recovery | operator-approved public runbook |
| docs/security/trust-model.md | /docs/security/trust-model | reviewed planning specification |
| docs/security/limitations.md | /docs/security/limitations | reviewed planning specification |
| docs/reference/contract-addresses.md | /docs/reference/contract-addresses | approved evidence manifest |
| docs/reference/route-capabilities.md | /docs/reference/route-capabilities | approved evidence manifest |
| docs/reference/release-evidence.md | /docs/reference/release-evidence | approved evidence manifest |
| docs/faq.md | /docs/faq | reviewed planning specification |
E01–E07 provide domain facts in their milestone Markdown. E08 assembles docs. L0 owns README, license, NOTICE with all third-party attribution, security reporting via verified GitHub private vulnerability reporting, contribution rules and release history. README covers purpose, scope, architecture, actual release URLs, verified clean-clone commands, environment, tests, evidence, limitations, attribution and license.
