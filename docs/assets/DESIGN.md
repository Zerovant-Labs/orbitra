# Orbitra documentation visual system

Shared by every SVG in `docs/assets/`. Self-contained SVGs, no external fonts, scripts or images.

## Canvas
- `viewBox` width 800 (mobile legible when GitHub scales to ~360px). Height varies. Hero is 1200x420.
- Minimum text size 14 (user units); body 15-16, titles 20-26. Font: `system-ui, -apple-system, "Segoe UI", sans-serif`; mono: `ui-monospace, SFMono-Regular, Menlo, monospace`.
- Stroke width 1.5 for boxes and arrows, 1 for hairlines. Corner radius 12 (cards), 8 (chips). Spacing grid 8.
- Every SVG has `<title>` and `<desc>`, `role="img"`, and a `<style>` block with the palette below.

## Palette (CSS classes in each SVG)
Dark (default, matches the dark theme in `apps/web/app/orbitra-ui.css`): bg #131110, surface #1d1a18, text #f4f2ec, muted #aca49c, line #5c524b, accent #ffb27a, ok #82e3b8, warn #f6c97c, err #ff9e95.
Light via `@media (prefers-color-scheme: light)`: bg #f2ede4, surface #f7f1e6, text #1c1d1f, muted #5b5e63, line #c6bbaa, accent #c4531b, ok #13734d, warn #8a5300, err #b3313b.
Classes: `.bg .surface .t .m .line .acc .accfill .okc .warnc .errc`. Never rely on color alone: pair status with a label or glyph.

## Components
Card = rounded rect (r 12) surface fill, line stroke. Accent card = accent stroke. Arrow = line stroke with a small triangular marker, dashed (`6 5`) for off-chain/observation, solid for authoritative flow. Chain badge = chip with mono text. Trust boundary = dashed rounded rect labelled in muted caps. Authoritative on-chain items carry an accent left bar; off-chain derived items do not.

## Truthfulness rules
Only depict what the code does: agents propose and humans approve; recovery exists only on `cctp-stellar-sepolia-usdc-v1`; LayerZero/Axelar carry `ORBLZ`/`ORBAX` test tokens, outbound only; inbound CCTP is assisted funding, not policy-controlled; Postgres is non-authoritative; testnet only.
