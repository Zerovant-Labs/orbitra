# Screenshot manifest

This folder mixes two generations of captures. Check the "UI" column before using one.

**Current UI (4 images, 2026-12-20).** Captured with headless Chrome (puppeteer-core) from a local dev server (`http://localhost:3000`) in **local fixture mode**. Treasury data shown in the app is fixture data: no testnet funds moved and nothing here is live evidence. Viewport-only, 1440x900 downscaled to 1280x800 on desktop, 390x844 on mobile. The Next.js development indicator was hidden; images are otherwise unedited. Theme is the one named in the filename.

**Pre-redesign (all other images).** Captured 2026-12-19/20 from the testnet deployment `https://orbitra.79-137-204-191.nip.io` with headless Chrome (Playwright), Ember theme, no wallet connected, so `/app/*` shows the signed-out state. They do not match the current UI (navigation, landing page, app layout, light theme) and have not been retaken. This also applies to the portal captures in `../after/`, which are not listed below. The `../before/` captures are older still and kept for comparison.

| File | Route | Viewport | Shows | UI |
|---|---|---|---|---|
| `screenshots/home-desktop-dark.png` | `/` | 1440x900 | Current landing page: hero and settlement trace, dark theme (fixture mode) | current |
| `screenshots/home-desktop-light.png` | `/` | 1440x900 | Current landing page, light theme (fixture mode) | current |
| `screenshots/product-desktop-dark.png` | `/product` | 1440x900 | Public marketing page | pre-redesign |
| `screenshots/integrations-desktop-dark.png` | `/integrations` | 1440x900 | Public marketing page | pre-redesign |
| `screenshots/demo-desktop-dark.png` | `/demo` | 1440x900 | Public marketing page | pre-redesign |
| `screenshots/status-desktop-dark.png` | `/status` | 1440x900 | Public marketing page | pre-redesign |
| `screenshots/docs-home-desktop-dark.png` | `/docs` | 1440x900 | Documentation portal page | pre-redesign |
| `screenshots/docs-policies-desktop-dark.png` | `/docs/concepts/policies` | 1440x900 | Documentation portal page | pre-redesign |
| `screenshots/app-overview-desktop-dark.png` | `/app` | 1440x900 | Current treasury overview with local fixture data, dark theme | current |
| `screenshots/app-policies-desktop-dark.png` | `/app/policies` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | pre-redesign |
| `screenshots/app-policies-new-desktop-dark.png` | `/app/policies/new` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | pre-redesign |
| `screenshots/app-transfers-desktop-dark.png` | `/app/transfers` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | pre-redesign |
| `screenshots/app-transfers-new-desktop-dark.png` | `/app/transfers/new` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | pre-redesign |
| `screenshots/app-approvals-desktop-dark.png` | `/app/approvals` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | pre-redesign |
| `screenshots/app-agents-desktop-dark.png` | `/app/agents` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | pre-redesign |
| `screenshots/app-recovery-desktop-dark.png` | `/app/recovery` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | pre-redesign |
| `screenshots/app-ledger-desktop-dark.png` | `/app/ledger` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | pre-redesign |
| `screenshots/app-audit-desktop-dark.png` | `/app/audit` | 1440x900 | Signed-out state: wallet connection / session authentication required; workspace navigation | pre-redesign |
| `screenshots/home-mobile-dark.png` | `/` | 390x844 | Current landing page hero on mobile, dark theme (fixture mode) | current |
| `screenshots/app-overview-mobile-dark.png` | `/app` | 390x844 | Signed-out state: wallet connection / session authentication required; workspace navigation | pre-redesign |
| `screenshots/docs-policies-mobile-dark.png` | `/docs/concepts/policies` | 390x844 | Documentation portal page | pre-redesign |
| `screenshots/app-policies-mobile-dark.png` | `/app/policies` | 390x844 | Signed-out state: wallet connection / session authentication required; workspace navigation | pre-redesign |
| `before/docs-policies-before-desktop-dark.png` | `/docs/concepts/policies` | 1440x900 | Documentation portal page (current, pre-redesign) | pre-redesign |
| `before/docs-policies-before-mobile-dark.png` | `/docs/concepts/policies` | 390x844 | Documentation portal page (current, pre-redesign) | pre-redesign |
| `before/docs-home-before-desktop-dark.png` | `/docs` | 1440x900 | Documentation portal page (current, pre-redesign) | pre-redesign |
