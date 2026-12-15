# Host A only · after G0 and explicit remote authorization
Dedicated Linux amd64 host, 8 CPU, 16 GiB RAM and 40 GiB free. macOS arm64 development uses Linux release containers. Require dependency pins, Python validation environment, Bash 5, the pinned Docker Compose CLI plugin, jq, shasum and rustup. Free ports 3000, 8080, 5432, 9090. Use an individual secure CLI login. `Zerovant-Labs/orbitra` already exists with the planning history and all eleven required refs. Use a clean clone and compare its starting commit and planning digest with the signed G0 record.

```bash
set -euo pipefail
git clone https://github.com/Zerovant-Labs/orbitra.git orbitra-host-a
cd orbitra-host-a
git fetch --prune origin
test -z "$(git status --porcelain)"
git ls-remote --heads origin
git merge-base --is-ancestor 8957cd7da3ae6e3a6852622cdc88bd363b801ebc origin/main
git config --get user.name
git config --get user.email
gh auth status --hostname github.com
gh repo view Zerovant-Labs/orbitra --json visibility,defaultBranchRef,viewerPermission
for tool in git gh rustc cargo stellar node pnpm forge solc jq
do
  "$tool" --version
done
docker compose version
df -h .
shasum -a 256 -c planning/SHA256SUMS
```

Stop on mismatches or missing tools. Publish the approved planning revision through maintainer review if its digest differs from the remote planning snapshot. Re-fetch immediately before assembling H0. Record every old ref SHA. Reconcile any new work through reviewed merges before advancing that ref.

## Host dependency pins

Docker Compose 5.6.0 release checksums by platform. Verify the downloaded binary before installing or executing it. Install it as a Docker CLI plugin on H0 hosts. [Compose release](https://github.com/docker/compose/releases/tag/v5.6.0).

| Platform | Release asset | SHA-256 |
|---|---|---|
| Linux amd64 | `docker-compose-linux-x86_64` | `40343e21ca777173e69cff5dbafeb37c6f81f3b0d57d9e597f036e95eb63e76a` |
| macOS arm64 | `docker-compose-darwin-aarch64` | `bd714a42b46e51757fc1121085b3096b9064e3f80d3ca5a991e33f44df4f43c9` |

Use the verified Docker Official Image index digests in Compose and Dockerfiles. Release builds select `linux/amd64`. Record both the selected base manifest digest and the built image digest in release evidence. [Docker Official Images](https://hub.docker.com/search?image_filter=official).

| Use | Image |
|---|---|
| Local and testnet database | `docker.io/library/postgres:17.12-bookworm@sha256:1eff563f6c868b9b433566e9f3cf6e5c79fbd3b95bf70ec7277d376cdbfc50d7` |
| Web build and runtime | `docker.io/library/node:22.22.0-bookworm-slim@sha256:dd9d21971ec4395903fa6143c2b9267d048ae01ca6d3ea96f16cb30df6187d94` |
| Rust build | `docker.io/library/rust:1.100.1-bookworm@sha256:e8e9a26557403bec5a37ba8b0c3f57ec0992f984ade7dee820071ab418a86b85` |
| Rust service runtime | `docker.io/library/debian:bookworm-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e` |
| Testnet reverse proxy | `docker.io/library/caddy:2.10.2-alpine@sha256:4c6e91c6ed0e2fa03efd5b44747b625fec79bc9cd06ac5235a779726618e530d` |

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
git switch -c host-a/h0 origin/main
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
for contract in treasury-policy rail-cctp rail-layerzero rail-axelar; do
  cargo build --locked --release --target wasm32v1-none --manifest-path "contracts/stellar/$contract/Cargo.toml"
done
forge build --offline
pnpm --recursive --if-present typecheck
pnpm --filter @orbitra/web build
docker compose config --quiet
bash scripts/test-db.sh
bash scripts/check-schema.sh
bash scripts/test-classifier.sh
bash scripts/doctor.sh L0
git status --short --untracked-files=all
bash scripts/scan-secrets.sh
git --literal-pathspecs add --pathspec-from-file="$FOUNDATION/foundation.files"
git diff --cached --name-only
git diff --cached --check -- . ':(exclude)AGENTS.md'
test "$(git show :AGENTS.md | shasum -a 256 | cut -d' ' -f1)" = "dc4ff5d90de90f8fd52991342f030d0305aead403782f12ecc0a3873f08e777e"
git diff --exit-code
git commit -m "chore: bootstrap Orbitra approved planning baseline"
git push -u origin host-a/h0
gh pr create --base main --head host-a/h0 --title 'Bootstrap the approved Orbitra foundation' --body 'Host A H0. Validate against the signed G0 review and attached foundation evidence.'
```

After maintainer acceptance, fetch the accepted `main` candidate. Verify the candidate tree equals the reviewed foundation tree. For the one-time H0 alignment, check ancestry and refuse to advance branches with contributions absent from the candidate. Ordinary push semantics independently reject any non-fast-forward race. Use an atomic batch so a concurrent diverging update prevents partial alignment. If the server rejects the update because a protection rule is active, use its reviewed promotion flow and reverify all refs before G1.

```bash
git fetch --prune origin
BASE=$(git rev-parse origin/main)
test "$(git rev-parse "$BASE^{tree}")" = "$(git rev-parse 'host-a/h0^{tree}')"
refs=(integration/v2 control/handoff work/e01-policy work/e02-settlement work/e03-cctp work/e04-layerzero work/e05-axelar work/e06-backend work/e07-agent-sdk work/e08-web-docs)
refspecs=()
for ref in "${refs[@]}"; do
  git merge-base --is-ancestor "origin/$ref" "$BASE"
  refspecs+=("$BASE:refs/heads/$ref")
done
git push --atomic origin "${refspecs[@]}"
for ref in main integration/v2 control/handoff work/e01-policy work/e02-settlement work/e03-cctp work/e04-layerzero work/e05-axelar work/e06-backend work/e07-agent-sdk work/e08-web-docs; do
  test "$(git ls-remote origin "refs/heads/$ref" | cut -f1)" = "$BASE"
done
printf 'Baseline %s\n' "$BASE"
```

All checks exit zero with explicit expected package coverage and no dirty generated files. Stop on ambiguous publication and compare refs before retry. Configure deletion and non-fast-forward restrictions before alignment. During authorized alignment, restrict the update to Host A. Before worker write access, require maintainer-reviewed changes on main, integration/v2 and control/handoff, and restrict ref updates to the approved maintainer/team along with required PR review. Protect worker branches against deletion and non-fast-forward updates. CODEOWNERS uses real organization users or teams with explicit write access. Test `orbitra-accept` on harmless C0 and controlled C2 PRs before making it required, and limit the required status to main and integration/v2. The control branch has signed coordination records and reviewed PRs. Verify the rules by API after applying them. Test both PRs on a disposable validation branch from BASE, close unmerged and confirm bootstrap refs. Publish the signed preflight handoff via reviewed control PR, collect eight checkout-only acknowledgements and publish G1 separately. Acknowledgement authorizes only bootstrap checks. Feature work requires a signed G1 release.

The input AGENTS.md intentionally preserves seven Markdown hard breaks. Only this file is excluded from generic end-of-line whitespace checking and is instead compared byte-for-byte by SHA. Record the baseline SHA in a subsequent signed control commit. The H0 acceptance record contains the final command logs, per-tool versions, tested kit digest, actual protection settings, classifier examples, all branch hashes and approved G1 signer. Run eight clean, independent checkout and doctor rehearsals before asking for G1. Record each worker slot, target directory, loopback ports, fixture mode and result.

## Validation boundaries
H0 creates shared scaffolding and unavailable entrypoints only. Readiness checks must exercise each registered package and identify scaffold coverage explicitly. Stage only files reviewed against the signed foundation inventory, including all generated outputs. The generated file list and SHA256SUMS are external kit inputs. Require `git status --porcelain` to be empty after the baseline commit. Publishing any new commit, updating refs and configuring repository rules require the founder's separate authorization. The real acceptance suite replaces baseline-only checks after implementation.
