# Host A only · after G0 and explicit remote authorization
Dedicated Linux amd64 host, 8 CPU, 16 GiB RAM and 40 GiB free. macOS arm64 development uses Linux release containers. Require dependency pins, Python validation environment, Bash 5, Compose v2, jq, shasum and rustup. Free ports 3000, 8080, 5432, 9090. Set BUNDLE to the absolute approved planning directory. Use individual secure CLI login. Ask organization owner to confirm creation rights and absence. A permission error never proves absence.

```bash
set -euo pipefail
test -d "$BUNDLE/planning"
test -z "$(find . -mindepth 1 -maxdepth 1 -print -quit)"
git config --get user.name
git config --get user.email
gh auth status --hostname github.com
gh api orgs/Zerovant-Labs --jq .login
gh repo list Zerovant-Labs --limit 1000 --json nameWithOwner --jq '.[].nameWithOwner'
for tool in git gh rustc cargo stellar node pnpm forge solc jq
do
  "$tool" --version
done
docker compose version
df -h .
(cd "$BUNDLE" && shasum -a 256 -c planning/SHA256SUMS)
```

Stop on incomplete permissions, matching repository, mismatches or missing tools. For an owner-provided existing empty remote use `git clone https://github.com/Zerovant-Labs/orbitra.git .` and verify empty `git ls-remote origin`, then use `git symbolic-ref HEAD refs/heads/main`. Omit init, create and remote add. Nonempty remotes require owner reconciliation.

## H0 kit
Only after G0 L0 authors a separately reviewed kit in FOUNDATION. Require a signed checksum inventory and explicit relative file list foundation.files. Inspect for symlinks, absolute paths, traversal, duplicates and planning collisions. Do not assume a hidden existing scaffold.

- Root Cargo.toml resolver 2 registers crates/{domain,settlement,rail-common,rail-cctp,rail-layerzero,rail-axelar,api,indexer,agent,sdk}, contracts/stellar/{treasury-policy,rail-cctp,rail-layerzero,rail-axelar} and examples/rust. Each has Cargo.toml, entrypoint specified by repository-layout.md, explicit numbered test targets and unavailable stubs. Root Cargo.lock, rust-toolchain.toml, foundry.toml with test root tests, remappings and vendored dependency digests. No deployable fake contracts.
- Root package.json, pnpm-workspace.yaml, pnpm-lock.yaml. Each of apps/web and packages/{sdk,generated-types} gets package.json, tsconfig.json and unavailable entrypoints. Provide app layout and home page. L0 owns spec/{openapi.yaml,domain-types.yaml,contract-events.yaml,fixtures/**} copied from planning/interfaces, crates/rail-common/src/lib.rs, packages/generated-types/src/index.ts, config/{local.json,testnet.schema.json}. Fixtures compile only for local tests.
- README.md, LICENSE (Apache-2.0), NOTICE, SECURITY.md, CONTRIBUTING.md, CHANGELOG.md, .gitignore excluding secrets, target, node_modules, .next, out, local evidence and environment files except .env.example. Nonsecret .env.example, compose.yaml, infra/release/{Caddyfile,api.Dockerfile,web.Dockerfile}, .github/CODEOWNERS, .github/workflows/{review.yml,gates.yml}. No deployment workflow.
- scripts/{bootstrap,doctor,generate,verify-worker,check-schema,test-db,test-classifier,provenance,scan-secrets,release-check,restore-check}.sh, scripts/classify.py and tests/lead/risk.json. Bootstrap installs locked dependencies only. Doctor verifies pins, hashes, network isolation, owned paths and baseline builds. Generate copies shared specifications and emits bindings. Implement verification/ci-policy.md. All checks fail closed on missing tools, missing cases or passing stubs. Register tracked files only.

## Assemble, check and publish
Initial locks are generated once during kit review, then frozen. Confirm separate operator identities and provider prerequisites without signing. Run in reviewed stages, inspecting all paths before staging and committing.

```bash
(cd "$FOUNDATION" && shasum -a 256 -c SHA256SUMS)
git init -b main
cp "$BUNDLE/AGENTS.md" .
cp -R "$BUNDLE/planning" .
while IFS= read -r path; do
  test -f "$FOUNDATION/$path"
  test ! -L "$FOUNDATION/$path"
  mkdir -p "$(dirname "$path")"
  cp "$FOUNDATION/$path" "$path"
done < "$FOUNDATION/foundation.files"
shasum -a 256 -c planning/SHA256SUMS
bash scripts/bootstrap.sh
bash scripts/generate.sh
cargo check --workspace --locked
pnpm --recursive --if-present typecheck
bash scripts/check-schema.sh
bash scripts/test-classifier.sh
bash scripts/doctor.sh L0
git status --short --untracked-files=all
bash scripts/scan-secrets.sh
git add -- AGENTS.md planning
git --literal-pathspecs add --pathspec-from-file="$FOUNDATION/foundation.files"
git diff --cached --name-only
git diff --cached --check -- . ':(exclude)AGENTS.md'
test "$(git show :AGENTS.md | shasum -a 256 | cut -d' ' -f1)" = "dc4ff5d90de90f8fd52991342f030d0305aead403782f12ecc0a3873f08e777e"
git diff --exit-code
git commit -m "chore: bootstrap Orbitra approved planning baseline"
BASE=$(git rev-parse HEAD)
gh repo create Zerovant-Labs/orbitra --public
git remote add origin https://github.com/Zerovant-Labs/orbitra.git
git push -u origin main
for ref in integration/v2 control/handoff work/e01-policy work/e02-settlement work/e03-cctp work/e04-layerzero work/e05-axelar work/e06-backend work/e07-agent-sdk work/e08-web-docs; do
  git push origin "$BASE:refs/heads/$ref"
done
for ref in main integration/v2 control/handoff work/e01-policy work/e02-settlement work/e03-cctp work/e04-layerzero work/e05-axelar work/e06-backend work/e07-agent-sdk work/e08-web-docs; do
  test "$(git ls-remote origin "refs/heads/$ref" | cut -f1)" = "$BASE"
done
printf 'Baseline %s\n' "$BASE"
```

All checks exit zero with explicit expected package coverage and no dirty generated files. Stop on ambiguous publication and compare refs before retry. Restrict main, integration/v2, control/handoff and branch permissions. Disable bypass, force pushes and deletion where supported. Verify C0 and C2 PRs on disposable validation branch from BASE, close unmerged and confirm bootstrap refs unchanged. Publish signed handoff via reviewed control PR, collect eight acknowledgements and publish G1 separately.

The input AGENTS.md intentionally preserves seven Markdown hard breaks. Only this file is excluded from generic end-of-line whitespace checking and is instead compared byte-for-byte by SHA. Create the status branch first from BASE, then review, merge and sign the packet update on control/handoff. Do not embed a baseline SHA in its own commit. The H0 acceptance record contains the final command logs, per-tool versions, tested kit digest, actual protection settings, classifier examples, all branch hashes and approved G1 signer.

## Validation boundaries
H0 creates shared scaffolding and unavailable entrypoints only. Do not call an example test, unused placeholder or zero-test run a passing financial verification. Stage only files reviewed against the signed foundation inventory, including all generated outputs. The generated file list and SHA256SUMS are external kit inputs. Use `git status --porcelain` after baseline commit and require an empty result before remote creation. Verify that the owner-selected GitHub repository name is available and publication is explicitly approved as a separate operator act. Scope a test-only readiness check for each registered package. The real acceptance suite replaces baseline-only checks after implementation.
