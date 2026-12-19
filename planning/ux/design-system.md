# Visual system
Sources: apps/web/app/theme.css, then the appended layers in apps/web/app/orbitra-ui.css (later rules win), src/ui and src/motion. Values below are read from source; contrast and performance budgets have not been measured against them.

## Brand and type
Orbitra lettering beside the original static slashed-ring mark (apps/web/public/brand/orbitra-mark.svg). Favicon uses symbol only. No partnership marks; the Stellar and Ethereum marks only name the two supported networks. Single-weight outline icons with accessible names.
Fonts are self-hosted in apps/web/public/fonts under SIL OFL 1.1 (NOTICE.txt): Space Grotesk (“Display”, 400–700) for headings and DM Sans (“Body”, 400/700) for text. Identifiers use JetBrains Mono if installed, else system monospace; no mono file is shipped. Tabular figures. Use 16px minimum inputs.

## Themes and color
Dark is the default; light is warm cream. Choice is stored in localStorage “orb-theme” and applied before first paint; the theme dial switches it. Light and dark pairs respectively: page #F2EDE4/#131110, surface #F7F1E6/#1D1A18, text #1C1D1F/#F4F2EC, muted #5B5E63/#ACA49C, primary #C4531B/#FFB27A, success #13734D/#82E3B8, warning #8A5300/#F6C97C, error #B3313B/#FF9E95, info #2856A6/#A3BFFF. Status is always text plus color. Chart order accent, warning, unknown with distinct patterns and labels.

## Shape and layout
Radius 22px cards, 14px small. Thin low-alpha borders. Page backdrop is a dot grid with soft radial tints. Cards are opaque; the navigation dock and dialogs may blur what is behind them. Gradients are limited to backdrop, washes, buttons and the hero payoff line. Content width up to 1240px. Main breakpoints 530, 820, 1000, 1100 and 1280px. No decorative chart data. Native controls and CSS grid.
Navigation is a centered dock of page links with icons, brand left, then Search (Cmd/Ctrl+K), theme dial and Launch testnet app. Link icons and the search label hide at 1280px and below; a menu dialog replaces the links at 1000px and below.
Buttons: primary with a shimmer on hover and focus only; secondary buttons derive from the primary color but stay visibly quieter. No underline on hover, no magnetic movement. Disabled uses muted text and an explicit reason.

## Motion
GSAP and Lenis (lerp 0.18) in src/motion; section reveals and short staggers. No cursor tilt on the hero. Hero network animation pauses off screen. Loading of backend data shows skeletons with a reveal into content; static content has none.

## Preloader
Full-screen SVG chain network branching from the Orbitra mark, separate wide and tall layouts. Stellar Testnet and Ethereum Sepolia are lit; other chains are dimmed and labeled as not supported. A counter at bottom right advances in random steps, holds at 99 until page load and fonts are ready, and runs at least 4.8 seconds; after that it reports a slow or offline network. Plays on every full load. It ignores pointer input, is hidden without script and under reduced motion, and has an 8-second CSS failsafe.

## Budgets
Targets, not yet measured: public initial compressed client JS ≤200 KiB, app ≤350 KiB before wallet lazy load, LCP ≤2.5s, CLS ≤0.1, INP ≤200ms with stated network and device.
