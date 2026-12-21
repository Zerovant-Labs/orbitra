# Website and workspace interaction contract

Reuse E08 primitives, marketing kit, app shell, wallet controller and theme CSS. Keep Orbitra mark, DM Sans body and Space Grotesk display with system sans fallbacks. Check OFL files before distribution. Light uses #f6f4ef background, #ffffff surface, #131518 text, #555a61 secondary and #b54a16 accent. Ember uses #0d0708, #161012, #f5f0eb, #c2b8b3 and #ffb27a respectively. Status foreground light/dark — confirmed #13734d/#82e3b8, waiting #8a5300/#ffd183, blocked #b3313b/#ffadb8, unknown secondary. Always add icon and text. No implied status by animation. Preserve brand motion only under normal motion preference.

Use 16/24 body, 14/20 labels, 20/28 section, 32/40 workspace heading, 56/64 public headline shrinking to 36/44 on mobile. Tabular numerals, monospace IDs with full copy and expandable display. Spacing 4,8,12,16,24,32,48px. Radius 12 controls, 18 panels, 1px dividers. Max content 1248, sidebar 252 at desktop, 24 gutters shrinking to 16. Header context lists organization, treasury, network, wallet and unmistakable mode. No gradients behind amounts. Reserved and in-flight show units and refresh age, no combined balance across unlike assets.

## Interaction defaults inherited by every screen

Keep skip link, landmark navigation, one h1, summary then controls then details. Full-page review before any signature, fee, irreversible action or destructive change. Primary action is the next permitted action for that role. Separate Cancel and Reclaim physically. At 768 collapse rail, preserve context before main. At <=600 show labeled cards instead of clipped columns. Full address on demand and always at signing. Minimum 44px touch controls and 2px high contrast focus ring with 2px offset. No hover-only information. Support 200% zoom, 320px reflow, keyboard-only and screen reader. Honor reduced motion without content loss. Focus first invalid summary, link each error to its input. Dialog traps focus, Escape restores trigger. Live updates announce changes politely, never steal focus. Never auto-scroll past amount or destination. Aim LCP <=2.5s, INP <=200ms and CLS <=0.1 at p75 on named test profile. Lazy load wallet providers only on explicit connection.

|State|Exact copy|Allowed action and data|
|---|---|---|
|Initial|Choose a treasury to continue.|Open treasury selector, or public navigation for public pages|
|Loading|Checking the latest record…|Keep prior read-only values with timestamp, aria-busy|
|Empty|No matching records.|Clear filters or use permitted creation action|
|Ready|Last verified {time} UTC|Review current fields. If unverified use unknown|
|Invalid|Check the highlighted fields.|Focus summary. Retain non-secret draft|
|Unauthorized|You don’t have access to this record.|Return to overview. Clear private data|
|Disconnected|Reconnect the approved wallet.|Restore return path, reauthenticate and recheck scope|
|Wrong network|Switch to {network} to continue.|Disable signature. Re-read chain and account|
|User refused|Signing cancelled. No new signature was submitted.|Return to review only before handoff|
|Expired|This approval or quote has expired.|Refresh, compare terms and request new approvals|
|Stale|These values need a fresh check.|Refresh source. No signing|
|Offline|Offline. Current settlement is unknown.|Read last scoped snapshot or verify local file only|
|Unavailable|Verification service unavailable.|Retry observation. No synthetic preparation|
|Partial|Some outcomes are still open.|Show counts and open leg links|
|Unknown|Checking the original transaction. Do not resend.|Follow original ID, escalate in incidents|
|Rejected|Blocked by {rule}. {nextStep}|Show observation, limit and age. No automatic fallback|
|Pending review|Finance review required. Further payment is locked.|Open invoice and review verified net|
|Confirmed|Verified at {time} UTC.|Show fact and exact effect, never imply invoice closure|
|Resumed|Your record was refreshed. Review before continuing.|Reload server state. No auto-sign|

Static content has no wallet or settlement mutation. Test unavailable static content through error fallback. Applicable test matrix is each listed control × allowed and denied actor × five widths × applicable states. Force wallet refusal, stale session, reload, browser back, double click, offline and cross-device return on every signing path. All irreversible buttons show “Review {action}”, full signer, network, asset and gross/net, exact destination, native and proceeds fees, deadline, consequences, confirm and back. On pending attempt disable other financial controls on that intent. Show “Operation unavailable on this route” for unsupported capability, remove the control for irrelevant operations. Never promise that an already signed payload can be recalled.

## Fields, refresh and disclosure

- Field types and bounds come from additions.openapi.yaml and frozen base spec. Display localized decimal strings with exact scale and a full-precision alternative. No parsing via floating point. Date input includes UTC conversion. Address labels include network, asset contract and verification method. Unverified beneficiary disables request for approval.
- Read cache key is environment, org, treasury, user, permission revision, route, filter and object ID. Purge on scope changes. Private data only in memory, Cache-Control private,no-store. Persist only opaque return path and safe display preferences. Save payment drafts on server. Snapshot export must never derive from currently visible rows.
- Refresh on foreground and explicit request. Poll active status using architecture/interfaces.md. Record server checkedAt separately from client request time. No observation means “Unknown”. Public proof pulls from revision-bound proof matrix. Every historical proof links its revision and limitation. Never invent a current timestamp.
- Public docs render canonical repository Markdown, linked through docs/README.md, with version, search, breadcrumbs, verified code and proof references. Sandbox and historical replay must never share signing context. On /verify use fragment token, erase it from history before POST, no external analytics, generic unavailable state for invalid or revoked links, exact expiry only for a previously authorized viewer. No referrer. Use only consented fields.
- Telemetry records route template, control test ID, coarse outcome, environment and latency. Exclude document contents, object IDs, bearer tokens, signatures and financial amounts. Respect consent. Public site copy “Move capital across chains. Verify what happened.” Supporting copy “Set treasury rules, follow supported testnet payments, and see which destination actions succeeded. Eligible beneficiaries can recover funded claims.” Label illustrative receipts and demo amounts. Testimonials and volume claims remain absent.

Base surface map, interaction-matrix.yaml and screens/ are one contract. Operation IDs resolve in product/permissions.yaml. Local controls change view, filter or local verification only. The test ID names the row and captures an accessible name, focus result and next action.
