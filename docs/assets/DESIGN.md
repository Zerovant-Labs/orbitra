# Orbitra documentation visual system

Shared by every SVG in `docs/assets/`. Self-contained SVGs, no external fonts, scripts or images.

## Canvas
- `viewBox` width 800 (mobile legible when GitHub scales to ~360px). Height varies. Hero is 1200x420.
- Minimum text size 14 (user units); body 15-16, titles 20-26. Font: `system-ui, -apple-system, "Segoe UI", sans-serif`; mono: `ui-monospace, SFMono-Regular, Menlo, monospace`.
- Stroke width 1.5 for boxes and arrows, 1 for hairlines. Corner radius 12 (cards), 8 (chips). Spacing grid 8.
- Every SVG has `<title>` and `<desc>`, `role="img"`, and a `<style>` block with the palette below.

## Palette (CSS classes in each SVG)
New and edited SVGs follow the web app Porcelain theme (`apps/web/app/orbitra-ui.css`). Dark (default): bg #1e1e1f, surface #262628, text #dbdbdd, muted #a2a2a6, line #353537, accent #63b3ed, ok #7fd0a8, warn #e3bc6a, err #f0989c.
Light via `@media (prefers-color-scheme: light)`: bg #f7f7f7, surface #fefefe, text #2c2c2e, muted #616165, line #e4e4e4, accent #1769aa, ok #1f7a52, warn #8a5a00, err #b4393f.
Classes: `.bg .surface .t .m .line .acc .accfill .okc .warnc .errc`. Never rely on color alone: pair status with a label or glyph.

## Components
Card = rounded rect (r 12) surface fill, line stroke. Accent card = accent stroke. Arrow = line stroke with a small triangular marker, dashed (`6 5`) for off-chain/observation, solid for authoritative flow. Chain badge = chip with mono text. Trust boundary = dashed rounded rect labelled in muted caps. Authoritative on-chain items carry an accent left bar; off-chain derived items do not.

## Truthfulness rules
Only depict what the code does: agents propose and humans approve; recovery exists only on `cctp-stellar-sepolia-usdc-v1`; LayerZero/Axelar carry `ORBLZ`/`ORBAX` test tokens, outbound only; inbound CCTP is assisted funding, not policy-controlled; Postgres is non-authoritative; testnet only.
