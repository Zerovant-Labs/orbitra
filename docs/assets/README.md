# Visual assets

Repository-native SVGs and screenshots used by the root [README](../../README.md) and these docs. Design rules are in [DESIGN.md](DESIGN.md).

## Inventory

| Path | Purpose |
| :--- | :--- |
| `hero/tallyrail-hero.svg` | Product hero banner (1200x420). |
| `diagrams/network-topology.svg` | Stellar-centric cross-chain topology. |
| `diagrams/provider-routes.svg` | Providers, assets and directional routes. |
| `diagrams/policy-engine.svg` | Policy rules and enforcement. |
| `diagrams/agent-approval.svg` | Agent proposal and human approval flow. |
| `diagrams/settlement-lifecycle.svg` | Intent lifecycle from draft to terminal. |
| `diagrams/success-vs-recovery.svg` | Successful settlement versus recoverable failure. |
| `diagrams/architecture.svg` | System components and trust boundaries. |
| `diagrams/security-boundaries.svg` | Authorization and security boundaries. |
| `diagrams/use-cases.svg` | Treasury management use cases. |
| `demo/Tallyrail-Demo.mp4` | Narrated 1080p demo (`2:48`, light theme), built by `scripts/demo/full-orbit.mjs`. |
| `demo/Tallyrail-Demo.srt` | English subtitles for the demo. |
| `demo/tallyrail-demo-preview.gif` | Animated GitHub preview linking to the full video. |
| `screenshots/` | Application screenshots, light theme. See [MANIFEST](screenshots/MANIFEST.md). |

## Editing

- SVGs are hand-authored, self-contained and use a `<style>` block with CSS classes in the web light theme. Edit them in a text editor and preview in a browser.
- Keep the `viewBox` width at 800 (hero 1200), text at 14 units or larger, and include `<title>` and `<desc>`.
- Do not add external fonts, scripts, remote images or large base64 payloads.
- Diagrams must match the code. Check [Supported routes](../SUPPORTED_ROUTES.md) and [Recovery](../RECOVERY.md) before changing a claim.
- Screenshots must be captured from the running app; never mock them up. Optimize before committing.
