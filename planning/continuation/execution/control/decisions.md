# Decision index

Historical architecture — planning/architecture/decisions-index.md. Imported R4 register — decisions/DECISIONS.md. Superseding decisions — decisions/ADR-R4-001-amend-r2-mandate.md.

21 December 2026 · L0 · D-060 records explicit owner direction on invoice credit. D-061–069 are proposed technical corrections. Source, receipt, finance and action states remain separate. R4 implementation, remote changes and live operations have no release authorization. New decisions append a permanent ID with affected tasks, impact, accepted alternative, reviewer, digest and independent recheck. No declaration of a historical gate approves this revision.

22 December 2026 · Founder · D-070 releases local R4 implementation on `planning/r4` and per-lane `work/*` branches. Scope: code, tests, docs and local evidence only. Still not authorized: pushes, deployments, signing, live or testnet transactions, funds, mainnet. Commits use the founder's git identity with no tool author or co-author lines. Live-proof packets (B-series live, R3, TRIAL) stay held until a separate operator approval. Effective G0-R4 for local work only; `evidence/lead/r4/G0.json` records this scope.

22 December 2026 · Founder instruction · D-071 starts local Stage B implementation (T-* tasks, all with `requires: [TRIAL]`) in parallel with Stage A integration. Start dependency on TRIAL is waived for local code and tests only. Acceptance, merge to main, release, and every live-proof claim stay gated on I01–I03, human gates G3–G7 and the five operator trials; evidence for these tasks must say "local only, TRIAL pending". No live transactions, deployments or signing.
