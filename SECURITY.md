# Security

Tallyrail is a **public testnet release** (`stellar:testnet` and Ethereum Sepolia `eip155:11155111`). It is **unaudited** and restricted to **test assets only**. Do not use mainnet keys, real customer funds, or production credentials.

## Reporting Vulnerabilities

Report security issues through GitHub private vulnerability reporting when available, or through a private channel with a Zerovant Labs repository maintainer. Do not include private keys, seed phrases, cookies, or RPC secrets in public issues or pull requests.

## R3 Security Controls

- **Authentication:** `TESTNET` mode enforces SEP-10 Ed25519 XDR and EIP-4361 SIWE (EIP-191 low-S) verification, requires `ORBITRA_ORIGIN` and `ORBITRA_AUTH_SIGNING_KEY` (fails closed when unset), applies fixed-window rate limits (`429` + `Retry-After`), and binds single-use challenges in PostgreSQL 17.
- **Sessions & Tenant Isolation:** `__Host-orbitra` cookies are `HttpOnly`, `Secure`, `SameSite=Strict`, paired with rotated `X-Orbitra-CSRF` tokens and forced PostgreSQL 17 Row Level Security (`38/38` tables with explicit `WITH CHECK`). Reserved `BOOTSTRAP_ORG_ID` is blocked from normal session/org routes.
- **Broadcast Integrity:** Signed Soroban envelopes submitted to `/api/v1/preparations/{id}/broadcast` are verified byte-for-byte against persisted unsigned payloads with strict Ed25519 checks and single-use leases. Ambiguous upstream outcomes return `HTTP 502 SUBMISSION_UNKNOWN` to prevent double sends.
- **Browser Wallet Scope (`SE-R3-01`):** Only allowlisted browser wallets are supported. WalletConnect and mobile QR are excluded. Invitation tokens stay strictly in React memory and are never persisted to browser storage or URLs.
- **Secret Hygiene:** `orb_dead_letter`, health telemetry, logs, and evidence validators redact tokens, cookies, DSNs, and private keys.
