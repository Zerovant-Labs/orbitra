# Orbitra documentation visual system

Shared by every SVG in `docs/assets/`. Self-contained SVGs, no external fonts, scripts or images.

## Canvas
- `viewBox` width 800 (mobile legible when GitHub scales to ~360px). Height varies. Hero is 1200x420.
- Minimum text size 14 (user units); body 15-16, titles 20-26. Font: `system-ui, -apple-system, "Segoe UI", sans-serif`; mono: `ui-monospace, SFMono-Regular, Menlo, monospace`.
- Stroke width 1.5 for boxes and arrows, 1 for hairlines. Corner radius 12 (cards), 8 (chips). Spacing grid 8.
- Every SVG has `<title>` and `<desc>`, `role="img"`, and a `<style>` block with the palette below.

## Palette (CSS classes in each SVG)
Dark (default, matches the Ember theme in `apps/web/app/theme.css`): bg #0d0708, surface #161012, text #F5F0EB, muted #C2B8B3, line #7A6E70, accent #FF8A4C, ok #EAE4DD, warn #FFD183, err #FFADB8.
Light via `@media (prefers-color-scheme: light)`: bg #FBF8F5, surface #FFFFFF, text #1C1412, muted #5E514D, line #B9ADA7, accent #C2410C, ok #3F3A36, warn #8A5A00, err #B4233A.
Classes: `.bg .surface .t .m .line .acc .accfill .okc .warnc .errc`. Never rely on color alone: pair status with a label or glyph.

## Components
Card = rounded rect (r 12) surface fill, line stroke. Accent card = accent stroke. Arrow = line stroke with a small triangular marker, dashed (`6 5`) for off-chain/observation, solid for authoritative flow. Chain badge = chip with mono text. Trust boundary = dashed rounded rect labelled in muted caps. Authoritative on-chain items carry an accent left bar; off-chain derived items do not.

## Truthfulness rules
Only depict what the code does: agents propose and humans approve; recovery exists only on `cctp-stellar-sepolia-usdc-v1`; LayerZero/Axelar carry `ORBLZ`/`ORBAX` test tokens, outbound only; inbound CCTP is assisted funding, not policy-controlled; Postgres is non-authoritative; testnet only.
