# Independent hosts
Host A provides the approved signing fingerprint and signed control SHA via the authenticated operations channel. Example E01 below. Use worker-specific row and separate clone per host.

| Worker | Branch | Slot |
|---|---|---|
| E01 | work/e01-policy | 1 |
| E02 | work/e02-settlement | 2 |
| E03 | work/e03-cctp | 3 |
| E04 | work/e04-layerzero | 4 |
| E05 | work/e05-axelar | 5 |
| E06 | work/e06-backend | 6 |
| E07 | work/e07-agent-sdk | 7 |
| E08 | work/e08-web-docs | 8 |
```bash
set -euo pipefail
WORKER=E01
BRANCH=work/e01-policy
git clone --no-checkout https://github.com/Zerovant-Labs/orbitra.git orbitra-e01
cd orbitra-e01
git fetch origin
git verify-commit "$HANDOFF_SHA"
test "$(git show -s --format=%GF "$HANDOFF_SHA")" = "$APPROVED_FINGERPRINT"
git merge-base --is-ancestor "$HANDOFF_SHA" origin/control/handoff
packet=$(git show "$HANDOFF_SHA:evidence/lead/handoff.json")
BASE=$(jq -er .baselineSha <<<"$packet")
test "$(jq -er --arg w "$WORKER" '.branches[$w]' <<<"$packet")" = "$BRANCH"
git switch --track "origin/$BRANCH"
test "$(git rev-parse HEAD)" = "$BASE"
test -z "$(git status --porcelain)"
shasum -a 256 -c planning/SHA256SUMS
test "$(shasum -a 256 planning/SHA256SUMS | cut -d' ' -f1)" = "$(jq -er .specDigest <<<"$packet")"
bash scripts/bootstrap.sh
bash scripts/doctor.sh "$WORKER"
test -z "$(git status --porcelain)"
```

Sign acknowledgement containing worker, branch, base, specDigest, doctor result, environment and ownership digest. Send only via approved operations channel. Host A publishes new signed G1 packet. Fetch and verify again, require exact baseline, authorized fingerprint and releasedWorkers membership. A failed host stays blocked. Resume later by ancestry checks.

Same-machine isolation uses `git worktree add --track -b work/e02-settlement ../orbitra-e02 origin/work/e02-settlement` from a prepared clone for an unused branch. Set slot N, separate target and pnpm store, Compose project orbitraN and loopback ports 3000+N, 8080+N, 5432+N, 9090+N. Never share credentials or mutable databases.
