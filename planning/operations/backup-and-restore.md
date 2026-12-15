# Recovery drill
Testnet RPO 15 minutes using continuous WAL archiving with archive_timeout=300s, nightly encrypted base backup and hourly logical export to operator-controlled immutable off-host storage. Encrypt evidence separately with signed five-minute manifests. Retain backups 30 days. Alert P1 after ten minutes archive lag. RTO two hours. Verify daily and restore before G6.

In an isolated private cluster verify signatures and recover to a consistent point. Disable senders. Run `bash scripts/restore-check.sh` to compare schema hashes, RLS, checkpoints, inbox uniqueness, audit head, outbox, holds, nonces, claims and per-asset totals against replay. Repair gaps with overlapping archive reads. Require operator and L0 sign-off, record actual RPO/RTO and only then switch traffic.
