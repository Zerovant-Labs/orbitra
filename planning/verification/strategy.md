# Verification layers
Every owned change receives local evidence. C0 verify changed links, claims and visual diff. C1 run focused unit checks and changed package typecheck. C2 run affected local and named PR checks. G runs only for converged boundaries, never on push. Distinguish synthetic, simulated and actual testnet observations in every packet. L0 validates planning with planning/validate.py. Product commands below are future obligations.

| Worker | Local critical command | Conditional job |
|---|---|---|
| E01 | cargo test --locked -p orbitra-domain -p orbitra-treasury-policy | critical-policy |
| E02 | cargo test --locked -p orbitra-settlement && forge test --offline --match-path 'tests/e02/*.t.sol' | critical-settlement |
| E03 | cargo test --locked -p orbitra-rail-cctp -p orbitra-soroban-cctp | critical-cctp |
| E04 | cargo test --locked -p orbitra-rail-layerzero -p orbitra-soroban-layerzero && forge test --offline --match-path 'tests/e04/*.t.sol' | critical-layerzero |
| E05 | cargo test --locked -p orbitra-rail-axelar -p orbitra-soroban-axelar | critical-axelar |
| E06 | bash scripts/test-db.sh && cargo test --locked -p orbitra-api -p orbitra-indexer | critical-backend |
| E07 | cargo test --locked -p orbitra-agent -p orbitra-sdk && pnpm --filter @orbitra/sdk test | critical-agent-sdk |
| E08 | pnpm --filter @orbitra/web typecheck && pnpm --filter @orbitra/web test | critical-web-docs |
scripts/verify-worker.sh selects affected Cargo packages, runs cargo fmt --check per package, cargo clippy --locked -p NAME --all-targets -- -D warnings and owner tests. Contract checkpoints build wasm32v1-none --release --locked, compare ABI and events and run native Soroban harness. Solidity checks use forge fmt --check on owned files and offline forge tests. E06 runs scripts/test-db.sh on disposable PG17, migrations and cross-tenant assertions. API-* responses validate against OpenAPI and exact fixture variants using scripts/check-schema.sh. E08 uses pnpm --filter @orbitra/web exec playwright test and pnpm --filter @orbitra/web build for integration. Run pnpm --filter @orbitra/sdk typecheck for SDK changes. All critical checks require expected nonzero test counts and no ignored required tests.

Put evidence-schema.yaml records in each milestone evidence file. Attach scoped console digest and separate Markdown handoff. SHA refers to the tested source before evidence-only attachment. Review source identity again on the final PR revision. G6 invokes scripts/release-check.sh once, including claims and schema drift, all critical regression jobs, release build and reviewed live proof integrity. No extra external calls from tests.

## Case linkage conventions
API-01 through API-51 extend T-023. Each BROWSER-UI-NN is a required parameterized case within T-029 through T-032 by surface. Every browser case opens the route via direct link, checks each listed action as the authorized actor, repeats with a restricted identity and verifies its screen-state-matrix entries. L01 through L08 are separate operator-owned live cases. The H coverage summary joins test-matrix.yaml with this case index and must reject missing live proof.
