import argparse
import os
import sys
from playwright.sync_api import sync_playwright

PUBLIC_ROUTES = [
    "/",
    "/product",
    "/how-it-works",
    "/integrations",
    "/developers",
    "/demo",
    "/security",
    "/status",
    "/about",
    "/privacy",
    "/terms",
]

APP_ROUTES = [
    "/app",
    "/app/accounts",
    "/app/agents",
    "/app/approvals",
    "/app/audit",
    "/app/ledger",
    "/app/onboarding",
    "/app/policies",
    "/app/policies/new",
    "/app/recovery",
    "/app/settings",
    "/app/transfers",
    "/app/transfers/new",
    "/app/treasuries",
]

DOCS_ROUTES = [
    "/docs",
    "/docs/getting-started/quickstart",
]

DYNAMIC_APP_ROUTES = [
    "/app/transfers/00000000-0000-4000-8000-000000000004",
]

ALL_ROUTES = PUBLIC_ROUTES + APP_ROUTES + DOCS_ROUTES + DYNAMIC_APP_ROUTES

ASSET_PATHS = [
    "/brand/orbitra-mark.svg",
    "/brand/orbitra-wordmark.svg",
    "/brand/orbitra-logo.svg",
]

RESPONSIVE_VIEWPORTS = [
    ("mobile-320", 320, 700),
    ("mobile-360", 360, 760),
    ("mobile-375", 375, 812),
    ("tablet-768", 768, 1024),
    ("laptop-1024", 1024, 768),
    ("desktop-1440", 1440, 900),
]

PAGE_AUDIT_JS = """() => {
  const vw = window.innerWidth;
  const sw = document.documentElement.scrollWidth;
  const h1 = document.querySelector('h1');
  const h1Box = h1 ? h1.getBoundingClientRect() : null;
  const bodyText = (document.body && document.body.innerText ? document.body.innerText : '').trim();

  const brandEls = Array.from(document.querySelectorAll('.mark, .orb-mark, .orb-brand-word, img[src*="orbitra"]'));
  const brandResults = brandEls.map((el) => {
    const r = el.getBoundingClientRect();
    const cs = getComputedStyle(el);
    const visible = cs.display !== 'none' && cs.visibility !== 'hidden' && parseFloat(cs.opacity || '1') > 0 && r.width > 0 && r.height > 0;
    if (el.tagName === 'IMG') {
      return {
        kind: 'img',
        visible,
        ok: el.complete && el.naturalWidth > 0 && visible,
        maskOrSrc: el.getAttribute('src') || '',
      };
    }
    const mask = cs.maskImage && cs.maskImage !== 'none' ? cs.maskImage : (cs.webkitMaskImage || '');
    const bg = cs.backgroundColor || '';
    const ok = mask.includes('/brand/orbitra-') && bg !== 'rgba(0, 0, 0, 0)' && bg !== 'transparent';
    return {
      kind: 'mask',
      visible,
      ok: visible ? ok : true,
      maskOrSrc: mask,
      bg,
    };
  });

  // Ensure zero frosted-glass blur across chrome, cards, hero, and dialogs
  const frostedHits = [];
  for (const sel of ['.pub-nav', '.app-top', '.card', '#hero-graph', '.hero-home .prooftape', '.sitebanner']) {
    for (const el of document.querySelectorAll(sel)) {
      const cs = getComputedStyle(el);
      const bf = cs.backdropFilter || cs.webkitBackdropFilter || 'none';
      if (bf && bf !== 'none') {
        frostedHits.push({ sel, bf });
      }
    }
  }

  return {
    vw,
    sw,
    overflowPx: Math.max(0, sw - vw),
    h1Present: Boolean(h1Box && h1Box.width > 0 && h1Box.height > 0),
    textLen: bodyText.length,
    brandCount: brandResults.length,
    brokenBrands: brandResults.filter((b) => !b.ok),
    frostedCount: frostedHits.length,
    frostedHits,
  };
}"""


def check_page_metrics(page, base_url: str, route: str, label: str, width: int, height: int) -> None:
    url = f"{base_url}{route}"
    page_errors = []
    console_errors = []
    failed_http = []

    def on_page_error(err):
        page_errors.append(str(err))

    def on_console(msg):
        if msg.type == "error":
            console_errors.append(msg.text)

    def on_response(resp):
        if resp.url.startswith(base_url) and resp.status >= 400:
            failed_http.append(f"{resp.status} {resp.url}")

    page.on("pageerror", on_page_error)
    page.on("console", on_console)
    page.on("response", on_response)
    try:
        resp = page.goto(url, wait_until="domcontentloaded", timeout=30000)
        page.wait_for_timeout(150)
        status = resp.status if resp else 0
        assert status == 200, f"[{label}] {route}: expected HTTP 200, got {status}"

        metrics = page.evaluate(PAGE_AUDIT_JS)
        assert not page_errors, f"[{label}] {route}: pageerror(s): {page_errors}"
        assert not console_errors, f"[{label}] {route}: console.error(s): {console_errors}"
        assert not failed_http, f"[{label}] {route}: HTTP >= 400 subresource(s): {failed_http}"
        assert metrics["overflowPx"] <= 1, (
            f"[{label}] {route}: horizontal overflow {metrics['overflowPx']}px "
            f"(scrollWidth={metrics['sw']}, innerWidth={metrics['vw']})"
        )
        assert metrics["h1Present"], f"[{label}] {route}: visible <h1> missing"
        assert metrics["textLen"] >= 80, f"[{label}] {route}: body text too short ({metrics['textLen']})"
        assert metrics["brandCount"] >= 1, f"[{label}] {route}: no Orbitra brand mark found"
        assert not metrics["brokenBrands"], f"[{label}] {route}: broken brand mark: {metrics['brokenBrands']}"
        assert metrics["frostedCount"] == 0, f"[{label}] {route}: backdrop-filter detected: {metrics['frostedHits']}"
    finally:
        page.remove_listener("pageerror", on_page_error)
        page.remove_listener("console", on_console)
        page.remove_listener("response", on_response)


def run_route_matrix(context, base_url: str, label: str, width: int, height: int) -> None:
    page = context.new_page()
    try:
        for route in ALL_ROUTES:
            check_page_metrics(page, base_url, route, label, width, height)
            print(f"[PASS] {label} ({width}x{height}) {route}", flush=True)
    finally:
        page.close()


def run_responsive_theme_sweep(browser, base_url: str) -> None:
    key_routes = ["/", "/app", "/app/policies/new", "/app/transfers/new", "/app/recovery"]
    for label, width, height in RESPONSIVE_VIEWPORTS:
        for theme in ("ember", "light"):
            context = browser.new_context(viewport={"width": width, "height": height})
            page = context.new_page()
            try:
                page.add_init_script(
                    f"""
                    try {{
                      localStorage.setItem('orb-theme', '{theme}');
                      localStorage.setItem('orbitra-hero-light', '{theme}');
                    }} catch {{}}
                    """
                )
                for route in key_routes:
                    check_page_metrics(page, base_url, route, f"{label}:{theme}", width, height)
                print(f"[PASS] {label} theme={theme} key routes clean", flush=True)
            finally:
                context.close()


def run_home_and_app_interactions(browser, base_url: str, screenshot_dir: str | None) -> None:
    context = browser.new_context(viewport={"width": 1440, "height": 900})
    page = context.new_page()
    try:
        resp = page.goto(f"{base_url}/", wait_until="domcontentloaded", timeout=30000)
        assert resp and resp.status == 200, "Failed to load / for interactive audit"
        page.wait_for_function(
            "() => { const el = document.querySelector('.preloader'); return !el || getComputedStyle(el).display === 'none'; }",
            timeout=12000,
        )
        page.wait_for_timeout(200)

        for asset in ASSET_PATHS:
            asset_status = page.evaluate(
                """async (assetPath) => {
                  const res = await fetch(assetPath);
                  return { status: res.status, textLen: (await res.text()).length };
                }""",
                asset,
            )
            assert asset_status["status"] == 200 and asset_status["textLen"] > 50, (
                f"Brand asset failed: {asset} -> {asset_status}"
            )

        # Verify transparent seamless navbar & sitebanner blend over hero starfield (zero frosted glass)
        blend_metrics = page.evaluate(
            """() => {
              const hero = document.querySelector('section.hero-home');
              const canvas = document.querySelector('canvas.orb-hero-starfield');
              const nav = document.querySelector('.pub-header .pub-nav');
              const banner = document.querySelector('.sitebanner');
              const hr = hero ? hero.getBoundingClientRect() : null;
              const cr = canvas ? canvas.getBoundingClientRect() : null;
              const navCs = nav ? getComputedStyle(nav) : null;
              const bannerCs = banner ? getComputedStyle(banner) : null;
              return {
                heroTop: hr ? Math.round(hr.top) : 999,
                heroHeight: hr ? Math.round(hr.height) : 0,
                canvasWidth: cr ? cr.width : 0,
                canvasHeight: cr ? cr.height : 0,
                navBg: navCs ? navCs.backgroundColor : '',
                navBorder: navCs ? navCs.borderTopColor : '',
                navBackdrop: navCs ? (navCs.backdropFilter || 'none') : '',
                bannerBg: bannerCs ? bannerCs.backgroundColor : '',
              };
            }"""
        )
        assert blend_metrics["canvasWidth"] > 0 and blend_metrics["canvasHeight"] > 0, (
            f"HeroStarfieldCanvas collapsed: {blend_metrics}"
        )
        assert blend_metrics["heroTop"] <= 4, (
            f"Hero did not blend up behind sitebanner/navbar cleanly: {blend_metrics}"
        )
        assert blend_metrics["navBg"] in ("rgba(0, 0, 0, 0)", "transparent"), (
            f"Unscrolled .pub-nav must be transparent to blend with hero: {blend_metrics}"
        )
        assert blend_metrics["bannerBg"] in ("rgba(0, 0, 0, 0)", "transparent"), (
            f"Unscrolled .sitebanner must be transparent: {blend_metrics}"
        )
        assert blend_metrics["navBackdrop"] == "none", (
            f"Frosted glass detected on .pub-nav: {blend_metrics}"
        )

        # Verify top-left wallet picker is positioned near left side of public nav without overlapping center .pub-links
        pub_trigger = page.locator('.pub-brand-left [data-testid="top-left-wallet-picker"]')
        assert pub_trigger.count() == 1, "Top-left wallet picker missing from .pub-nav"
        trig_box = pub_trigger.bounding_box()
        assert trig_box and trig_box["x"] < 460 and trig_box["y"] < 140, (
            f"Public wallet picker not positioned top-left: {trig_box}"
        )
        links_box = page.locator('.pub-nav .pub-links').bounding_box()
        assert links_box and (trig_box["x"] + trig_box["width"]) <= links_box["x"] + 1, (
            f"Top-left wallet trigger overlaps center nav links: trigger={trig_box} links={links_box}"
        )

        if screenshot_dir:
            os.makedirs(screenshot_dir, exist_ok=True)
            page.screenshot(path=os.path.join(screenshot_dir, "home-ember-blend.png"), full_page=False)

        # Toggle theme via ThemeDial canvas/trigger or data-theme switcher -> light
        page.evaluate(
            """() => {
              document.documentElement.dataset.theme = 'light';
              localStorage.setItem('orb-theme', 'light');
              localStorage.setItem('orbitra-hero-light', 'light');
              window.dispatchEvent(new CustomEvent('orbitra-theme-change', { detail: 'light' }));
            }"""
        )
        page.wait_for_timeout(160)
        if screenshot_dir:
            page.screenshot(path=os.path.join(screenshot_dir, "home-light-blend.png"), full_page=False)

        # Scroll down and verify .pub-header.is-scrolled gains opaque background without backdrop blur
        page.evaluate("() => window.scrollTo(0, 260)")
        page.wait_for_timeout(150)
        scrolled = page.evaluate(
            """() => {
              const header = document.querySelector('.pub-header');
              const nav = document.querySelector('.pub-header .pub-nav');
              const cs = nav ? getComputedStyle(nav) : null;
              return {
                hasScrolled: Boolean(header && header.classList.contains('is-scrolled')),
                navBg: cs ? cs.backgroundColor : '',
                navBackdrop: cs ? (cs.backdropFilter || 'none') : '',
              };
            }"""
        )
        assert scrolled["hasScrolled"], f"Missing .is-scrolled on scroll: {scrolled}"
        assert scrolled["navBg"] not in ("rgba(0, 0, 0, 0)", "transparent"), (
            f"Scrolled .pub-nav should use solid surface fill: {scrolled}"
        )
        assert scrolled["navBackdrop"] == "none", f"Scrolled nav must not use backdrop-filter: {scrolled}"

        # Restore Ember and test HeroGraph settlement tabs
        page.evaluate("() => window.scrollTo(0, 0)")
        page.evaluate(
            """() => {
              document.documentElement.dataset.theme = 'ember';
              window.dispatchEvent(new CustomEvent('orbitra-theme-change', { detail: 'ember' }));
            }"""
        )
        rail_tabs = page.locator('#hero-graph [role="tab"], .graph [role="tab"]')
        if rail_tabs.count() >= 3:
            for idx in range(3):
                tab = rail_tabs.nth(idx)
                tab.click()
                page.wait_for_timeout(40)
                assert tab.get_attribute("aria-selected") == "true"

        # Workspace checks: top-left wallet picker modal, /app/policies/new UTC defaults, /app/transfers/new ORBAX 6-dec
        page.goto(f"{base_url}/app", wait_until="domcontentloaded", timeout=30000)
        page.wait_for_function(
            "() => { const el = document.querySelector('.preloader'); return !el || getComputedStyle(el).display === 'none'; }",
            timeout=12000,
        )
        page.wait_for_timeout(150)
        app_trigger = page.locator('.app-top-left [data-testid="top-left-wallet-picker"]')
        assert app_trigger.count() == 1, "Top-left wallet picker missing in .app-top-left"
        app_box = app_trigger.bounding_box()
        assert app_box and app_box["x"] < 560 and app_box["y"] < 90, (
            f"Workspace wallet picker not positioned top-left: {app_box}"
        )
        app_trigger.click()
        modal = page.locator('dialog[aria-labelledby="global-wallet-picker-title"]')
        assert modal.count() == 1, "Global wallet picker modal failed to open"
        page.wait_for_function(
            "() => { const d = document.querySelector('dialog[aria-labelledby=\"global-wallet-picker-title\"]'); return Boolean(d && getComputedStyle(d).opacity === '1'); }",
            timeout=5000,
        )
        modal_text = modal.inner_text()
        for expected_wallet in ("Varial", "LOBSTR", "xBull", "Hana", "Albedo"):
            assert expected_wallet in modal_text, f"Missing wallet {expected_wallet} in picker"
        if screenshot_dir:
            page.screenshot(path=os.path.join(screenshot_dir, "workspace-wallet-picker.png"), full_page=False)
        page.keyboard.press("Escape")
        page.wait_for_timeout(80)

        page.goto(f"{base_url}/app/policies/new", wait_until="domcontentloaded", timeout=30000)
        page.wait_for_timeout(120)
        start_val = page.input_value("#np-start")
        assert start_val.endswith("Z") and not start_val.startswith("2026-12-18"), (
            f"Expected dynamic future UTC timestamp, got {start_val}"
        )
        assert page.locator("#np-approvers").count() == 1, "Missing multi-approver textarea #np-approvers"
        assert page.locator("#np-threshold").count() == 1, "Missing quorum #np-threshold"

        page.goto(f"{base_url}/app/transfers/new", wait_until="domcontentloaded", timeout=30000)
        page.wait_for_timeout(120)
        asset_options = page.locator("#nt-asset option").all_text_contents()
        assert any("ORBAX (6 decimals)" in opt for opt in asset_options), (
            f"Expected ORBAX (6 decimals) option, got: {asset_options}"
        )
        assert not any("ORBAX (7 decimals)" in opt for opt in asset_options), (
            f"Found stale ORBAX (7 decimals) option: {asset_options}"
        )
        page.select_option("#nt-route", "its-stellar-sepolia-orbax-v1")
        page.fill("#nt-gross", "1000001")
        page.wait_for_timeout(60)
        assert "Invalid amount" not in page.inner_text("main"), (
            "6-decimal ORBAX amount 1000001 must NOT trigger 7th-digit dust warning"
        )
        page.select_option("#nt-route", "cctp-stellar-sepolia-usdc-v1")
        page.fill("#nt-gross", "10000001")
        page.wait_for_timeout(60)
        assert "seventh-digit dust" in page.inner_text("main"), (
            "7th-digit dust warning did not render on CCTP 7->6 route"
        )

        print("[PASS] Seamless navbar/banner blend, top-left ZekCap wallet picker, policies/new, and transfers/new precision verified", flush=True)
    finally:
        context.close()


def main() -> int:
    parser = argparse.ArgumentParser(description="Orbitra Playwright E2E verifier")
    parser.add_argument("--base-url", required=True)
    parser.add_argument("--screenshot-dir", default="")
    args = parser.parse_args()
    base_url = args.base_url.rstrip("/")
    screenshot_dir = args.screenshot_dir.strip() or None

    with sync_playwright() as p:
        browser = p.chromium.launch(headless=True)
        try:
            desktop = browser.new_context(viewport={"width": 1440, "height": 900})
            try:
                run_route_matrix(desktop, base_url, "desktop", 1440, 900)
            finally:
                desktop.close()

            mobile = browser.new_context(viewport={"width": 375, "height": 812})
            try:
                run_route_matrix(mobile, base_url, "mobile", 375, 812)
            finally:
                mobile.close()

            run_responsive_theme_sweep(browser, base_url)
            run_home_and_app_interactions(browser, base_url, screenshot_dir)
        finally:
            browser.close()

    print(
        f"Playwright E2E verified: {len(ALL_ROUTES)} routes x 2 viewports + {len(RESPONSIVE_VIEWPORTS)} responsive viewports x 2 themes + interactive UI/wallet checks",
        flush=True,
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
