# Screenshot manifest

Captured 2026-12-19/20 from the live testnet deployment `https://orbitra.79-137-204-191.nip.io` with headless Chrome (Playwright). Unedited apart from PNG palette optimization and downscaling to <=1280px wide. Viewport 1440x900 desktop or 390x844 mobile, viewport-only (not full page).

Theme note: the app only ships Ember (default) and Dark themes; there is no light theme, and `prefers-color-scheme: light` does not change it. Light-mode captures were therefore discarded, not faked. Every capture below reports `data-theme=ember`.

Gating note: no wallet was connected. Every `/app/*` route renders its genuine signed-out state ('Session authentication required / Connect your wallet to continue', Role: PUBLIC, Wallet disconnected). They show real layout and navigation, not treasury data. Public pages (`/`, `/product`, `/integrations`, `/demo`, `/status`, `/docs`) show real content.

| File | Route | Viewport | Shows | KB |
|---|---|---|---|---|
| `screenshots/home-desktop-dark.png` | `/` | 1440x900 | Landing page: hero and interactive settlement graph | 204 |
| `screenshots/product-desktop-dark.png` | `/product` | 1440x900 | Public marketing page | 72 |
| `screenshots/integrations-desktop-dark.png` | `/integrations` | 1440x900 | Public marketing page | 65 |
| `screenshots/demo-desktop-dark.png` | `/demo` | 1440x900 | Public marketing page | 84 |
| `screenshots/status-desktop-dark.png` | `/status` | 1440x900 | Public marketing page | 48 |
| `screenshots/docs-home-desktop-dark.png` | `/docs` | 1440x900 | Documentation portal page | 55 |
| `screenshots/docs-policies-desktop-dark.png` | `/docs/concepts/policies` | 1440x900 | Documentation portal page | 75 |
| `screenshots/app-overview-desktop-dark.png` | `/app` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | 46 |
| `screenshots/app-policies-desktop-dark.png` | `/app/policies` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | 51 |
| `screenshots/app-policies-new-desktop-dark.png` | `/app/policies/new` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | 52 |
| `screenshots/app-transfers-desktop-dark.png` | `/app/transfers` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | 51 |
| `screenshots/app-transfers-new-desktop-dark.png` | `/app/transfers/new` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | 52 |
| `screenshots/app-approvals-desktop-dark.png` | `/app/approvals` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | 50 |
| `screenshots/app-agents-desktop-dark.png` | `/app/agents` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | 52 |
| `screenshots/app-recovery-desktop-dark.png` | `/app/recovery` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | 52 |
| `screenshots/app-ledger-desktop-dark.png` | `/app/ledger` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | 53 |
| `screenshots/app-audit-desktop-dark.png` | `/app/audit` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | 53 |
| `screenshots/home-mobile-dark.png` | `/` | 390x844 | Landing page: hero and interactive settlement graph | 62 |
| `screenshots/app-overview-mobile-dark.png` | `/app` | 390x844 | Signed-out state: wallet connection / session authentication required; workspace navigation | 22 |
| `screenshots/docs-policies-mobile-dark.png` | `/docs/concepts/policies` | 390x844 | Documentation portal page | 10 |
| `screenshots/app-policies-mobile-dark.png` | `/app/policies` | 390x844 | Signed-out state: wallet connection / session authentication required; workspace navigation | 23 |
| `before/docs-policies-before-desktop-dark.png` | `/docs/concepts/policies` | 1440x900 | Documentation portal page (current, pre-redesign) | 75 |
| `before/docs-policies-before-mobile-dark.png` | `/docs/concepts/policies` | 390x844 | Documentation portal page (current, pre-redesign) | 10 |
| `before/docs-home-before-desktop-dark.png` | `/docs` | 1440x900 | Documentation portal page (current, pre-redesign) | 55 |
