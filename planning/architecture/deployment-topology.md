# Testnet host
```mermaid
flowchart TD
  Browser -->|443| Caddy
  Caddy -->|3000| Next
  Caddy -->|8080| Axum
  Axum --> DB[(PostgreSQL 5432)]
  Indexer --> DB
  Outbox --> DB
  Migrator --> DB
  Operator -->|private 9090| Metrics
  Indexer --> RPC
  Outbox --> RPC
  DB --> Backup
```
A dedicated Linux amd64 host runs one Compose project with named encrypted database and evidence volumes. Expose only TCP 80 for TLS redirection/challenge and 443. Bind all application services to a private network. Caddy routes /api/*, /healthz and /readyz to Axum, remainder to Next. No caching of authenticated content. Single authoritative migration runner, API and worker processes from pinned image digests, separate roles. Future production uses redundant nodes, managed private database, operator-controlled secrets and quorum approval in a separate account.
