# Host, release and incident procedure

## Local planning verification

Use Python 3.14 with scripts/requirements.txt or uv run --no-project --with-requirements scripts/requirements.txt python planning/continuation/validate.py. Run from the repository root. The validator copies only the sealed R2.1 inventory to a temporary directory. Original planning/validate.py assumes no later planning files and will reject the expanded tree if run directly. Check with git status --ignored --short planning/continuation to detect hidden new files. Do not change the original seal.

## H0 after signed authorization only

Preserve main and control/handoff. Human maintainer records owner, approved planning commit, repo URL, plan checksum and integration permissions. Verify OS, free space, Docker Compose, Node 22.22.0, pnpm 10.32.1, Rust 1.100.1, wasm32v1-none, Python 3.14 and pinned dependencies. Install contract tools with the reviewed scripts/install-contract-tools.sh on supported hosts. Forge 1.5.1 and solc 0.8.30. Verify Stellar CLI and provider SDK compatibility separately before any testnet use. Never reuse production credentials.

~~~bash
git ls-remote --heads origin
gh pr list --repo Zerovant-Labs/orbitra --state open
git status --short --branch
git rev-parse HEAD
shasum -a 256 planning/continuation/SHA256SUMS
bash scripts/bootstrap.sh
bash scripts/doctor.sh L0
.orbitra/python/bin/python planning/continuation/validate.py
bash scripts/test-classifier.sh
~~~

Compare every output to the approval record. Stop on mismatch. Only after explicit remote publication authority and confirming target refs absent, Host A creates integration/r4 and control/orbitra-next at APPROVED_SHA. No forced updates. Require L0-only control writes and maintainer-only merges, verify actual settings. After remote grant, verify a fresh clone and an authorized task branch write with the host present. No blanket account permissions.

~~~bash
git push origin "${APPROVED_SHA}:refs/heads/integration/r4"
git push origin "${APPROVED_SHA}:refs/heads/control/orbitra-next"
git ls-remote origin refs/heads/integration/r4 refs/heads/control/orbitra-next
~~~

For a separate host use a clean clone per slot. All uppercase parameters are runtime values from the authorized lease. No copied secrets or private working trees. Within one machine use git worktree add -b "work/$TASK/g$GEN" "../orbitra-$SLOT" "$BASE" instead of a second clone after fetching. Never share build paths or a mutable branch.

~~~bash
git clone --branch integration/r4 https://github.com/Zerovant-Labs/orbitra.git "orbitra-$SLOT"
cd "orbitra-$SLOT"
git fetch origin control/orbitra-next integration/r4
git show origin/control/orbitra-next:planning/continuation/execution/control/leases.yaml
git switch -c "work/$TASK/g$GEN" "$BASE"
test "$(git rev-parse HEAD)" = "$BASE"
bash scripts/bootstrap.sh
source scripts/worker-env.sh "$LANE"
export ORBITRA_GATEWAY_PORT=$((8000 + ORBITRA_SLOT))
export ORBITRA_ORIGIN="http://localhost:$ORBITRA_WEB_PORT"
bash scripts/doctor.sh "$LANE"
git status --short
~~~

Use bash for worker-env.sh. Lanes allocate independent ports, compose namespaces, Cargo targets and Foundry caches. Stop old slot services before changing lanes. Test LOCAL only with docker compose up -d db, run isolated database checks via ORBITRA_RUN_LIVE_PG_TESTS=1 bash scripts/test-db.sh, then docker compose up -d api indexer web. Check /healthz, /readyz, /api/v1/capabilities and /status. Never claim a skipped database suite. Authorize each release separately. Source secrets from an operator-managed store only. Keep wallet profiles separate. Do not commit .env, private keys, customer files or raw credentials.

## Operations

Reuse compose.yaml, planning/operations/configuration.yaml and operations runbooks under planning, subject to these deltas. Pin Postgres 17.12, Docker images by accepted digest and verified TLS endpoint. No public database, metrics or indexer. Only same-origin proxy for browser operations. Confirm funding allowance, RPC quotas and archive availability with operators before release. Assume no paid capacity. Limit probes to one per route per 30s with jitter, one outstanding call per dependency. Back off on 429. Mark unknown after 90s. Track route_probe_age_seconds, finality_lag_seconds, cursor_gap, unresolved_intents, oldest_unknown_seconds, claim_mismatch_total, posting_conflicts_total, ttl_remaining_ledgers and outbox_age_seconds. Labels restricted to environment, provider, route and result.

Any ledger conflict, lost authority, executable mismatch or suspected duplicate is immediate incident. Page operator and L0, disable affected preparation, preserve original references and independently safe claims. Investigate unknown submissions immediately, escalate after 15 minutes. Three failed probes or a 5-minute cursor gap trigger degraded mode. Alert before persistent storage reaches 20% of configured TTL. Verify simulation restoration, replay protection and balances before resume. Never delete old event evidence. Require fresh healthy probes, independent reconciliation and operator approval before reset.

Stage schema first, read both revisions, shadow-reconcile, enable one authorized test treasury per route, then compare receipts. Roll back client flags and restore the prior compatible release without dropping evidence tables. Encrypted daily PostgreSQL backup plus WAL to isolated storage. Target RPO 5 min and RTO 60 min, unproven until drill. Restore disconnected from broadcasters. Rebuild projections from last safe cursor, recheck every unknown hash and reconcile totals before authenticated writes. Record actual time, gaps, remaining risks and approval. Follow planning/operations/incident-runbook.md and backup-and-restore.md for detailed steps. Material changes reopen G6. No mainnet launch authority.
