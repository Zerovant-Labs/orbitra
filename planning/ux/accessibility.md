# Reduced motion
Under prefers-reduced-motion: CSS transitions and animations are off, the preloader and hero particles are hidden, GSAP choreography and Lenis smooth scrolling do not start, and the theme changes without a view transition. The preloader is decorative (aria-hidden) and ignores pointer input, but it visually covers the page for at least 4.8 seconds; check keyboard focus visibility during that time.

# Acceptance
Target WCAG 2.2 AA. Use landmarks, skip link, real headings, label and describe inputs, visible 3px focus outline with 2px offset, logical DOM order, 44px targets and no pointer-only controls. Test 4.5:1 text and 3:1 large text/UI contrast in both themes. Errors move focus to a linked summary. Avoid announcing every timer tick. Dialogs trap and restore focus. Provide full identifiers to screen readers, amounts with units and chain, non-color status text, and labeled horizontal overflow on data tables.

For every BROWSER-UI-* case use Chromium and WebKit at 390, 768 and 1440px. Test keyboard-only menu, tabs, dialogs and Escape, reduced motion, 200% zoom, 320px reflow, dark mode, screen reader narration, failed network and every listed state. Record browser version, viewport, route, outcome and redacted captures. Release requires zero critical or serious accessibility issues and direct human review of wallet confirmation, recovery and balance reading.
