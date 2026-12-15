# Local setup

Follow the signed handoff on `control/handoff`. From a clean checkout run `bash scripts/bootstrap.sh` and `bash scripts/doctor.sh E01` with your worker ID. To start services, use `source scripts/worker-env.sh E01`. The worker slot selects the Compose project, host ports and local build outputs. Standard install caches depend only on pinned release inputs. Workspace packages and generated outputs remain checkout-local.

Use `docker compose up -d --wait db` for an isolated local database. To start the API and web foundation, use `docker compose --profile foundation up -d --build api web`. Foundation readiness responds with HTTP 503. E06 owns actual migration and service readiness implementation. `bash scripts/test-db.sh` rehearses the canonical planning DDL on an isolated PostgreSQL 17 instance. Run owner checks with `bash scripts/verify-worker.sh E01`. Stop local services with `docker compose down`.

Local fixtures have no wallet signer, funding or live execution authority.
