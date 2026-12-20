import argparse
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

PAGE_AUDIT_JS = """() => {
  const vw = window.innerWidth;
  const sw = document.documentElement.scrollWidth;
  const h1 = document.querySelector('h1');
  const h1Box = h1 ? h1.getBoundingClientRect() : null;
  const bodyText = (document.body && document.body.innerText ? document.body.innerText : '').trim();

  // Verify brand marks/wordmarks rendered via CSS maskImage or img
  const brandEls = Array.from(document.querySelectorAll('.orb-mark, .orb-brand-word, .orb-landing-emblem, img[src*="orbitra"]'));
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

  // BAN-11: forbid curved thick left-border AI accent stripes on visible containers
  const ban11Hits = [];
  for (const el of document.querySelectorAll('*')) {
    const cs = getComputedStyle(el);
    if (cs.display === 'none' || cs.visibility === 'hidden') continue;
    const r = el.getBoundingClientRect();
    if (r.width < 12 || r.height < 12) continue;
    const bl = parseFloat(cs.borderLeftWidth || '0');
    const bt = parseFloat(cs.borderTopWidth || '0');
    const br = parseFloat(cs.borderRightWidth || '0');
    const bb = parseFloat(cs.borderBottomWidth || '0');
    const rTL = parseFloat(cs.borderTopLeftRadius || '0');
    const rBL = parseFloat(cs.borderBottomLeftRadius || '0');
    if ((rTL >= 4 || rBL >= 4) && bl >= 2.5 && bt <= 1.5 && br <= 1.5 && bb <= 1.5) {
      ban11Hits.push({ tag: el.tagName, cls: String(el.className || ''), bl, rTL, rBL });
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
    ban11Count: ban11Hits.length,
    ban11Hits: ban11Hits.slice(0, 5),
  };
}"""


def run_route_matrix(context, base_url: str, label: str, width: int, height: int) -> None:
    page = context.new_page()
    try:
        for route in ALL_ROUTES:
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

            resp = page.goto(url, wait_until="domcontentloaded", timeout=30000)
            page.wait_for_timeout(150)

            try:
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
                assert metrics["brandCount"] >= 1, f"[{label}] {route}: no Orbitra brand mark/wordmark found"
                assert not metrics["brokenBrands"], (
                    f"[{label}] {route}: broken brand mask/image: {metrics['brokenBrands']}"
                )
                assert metrics["ban11Count"] == 0, (
                    f"[{label}] {route}: BAN-11 curved left-border stripe found: {metrics['ban11Hits']}"
                )
            finally:
                page.remove_listener("pageerror", on_page_error)
                page.remove_listener("console", on_console)
                page.remove_listener("response", on_response)

            print(f"[PASS] {label} ({width}x{height}) {route}", flush=True)
    finally:
        page.close()


def run_home_interactions(browser, base_url: str) -> None:
    context = browser.new_context(viewport={"width": 1440, "height": 900})
    page = context.new_page()
    try:
        resp = page.goto(f"{base_url}/", wait_until="domcontentloaded", timeout=30000)
        assert resp and resp.status == 200, "Failed to load / for interactive audit"
        page.wait_for_timeout(200)

        # Verify static SVG mask files resolve with HTTP 200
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

        # Hero bounds & word budget (no HERO_TEXT_OVERLOAD)
        hero_metrics = page.evaluate(
            """() => {
              const hero = document.querySelector('section.orb-landing');
              const copy = document.querySelector('.orb-landing-copy');
              const canvas = document.querySelector('canvas.orb-landing-shader');
              const hr = hero ? hero.getBoundingClientRect() : null;
              const cr = canvas ? canvas.getBoundingClientRect() : null;
              const words = (copy ? copy.innerText : '').trim().split(/\\s+/).filter(Boolean).length;
              return {
                heroHeight: hr ? hr.height : 0,
                canvasWidth: cr ? cr.width : 0,
                canvasHeight: cr ? cr.height : 0,
                copyWords: words,
                initialTheme: document.documentElement.getAttribute('data-theme'),
                initialLight: hero ? hero.getAttribute('data-light') : null,
              };
            }"""
        )
        assert hero_metrics["canvasWidth"] > 0 and hero_metrics["canvasHeight"] > 0, (
            f"Hero canvas collapsed: {hero_metrics}"
        )
        assert hero_metrics["heroHeight"] <= 1100, (
            f"Hero height too tall ({hero_metrics['heroHeight']}px) on 1440x900"
        )
        assert hero_metrics["copyWords"] <= 85, (
            f"HERO_TEXT_OVERLOAD: hero copy has {hero_metrics['copyWords']} words"
        )

        # Verify canvas backing buffer stays synced across viewport resize without freezing rAF
        page.set_viewport_size({"width": 1600, "height": 900})
        page.wait_for_timeout(120)
        resized_canvas = page.evaluate(
            """() => {
              const canvas = document.querySelector('canvas.orb-landing-shader');
              if (!canvas) return null;
              const r = canvas.getBoundingClientRect();
              const dpr = Math.min(1.5, Math.max(1, window.devicePixelRatio || 1));
              return {
                width: canvas.width,
                height: canvas.height,
                expectedW: Math.round(r.width * dpr),
                expectedH: Math.round(r.height * dpr),
              };
            }"""
        )
        assert resized_canvas is not None and abs(resized_canvas["width"] - resized_canvas["expectedW"]) <= 1, (
            f"Hero canvas width drifted after resize: {resized_canvas}"
        )
        assert abs(resized_canvas["height"] - resized_canvas["expectedH"]) <= 1, (
            f"Hero canvas height drifted after resize: {resized_canvas}"
        )
        page.set_viewport_size({"width": 1440, "height": 900})
        page.wait_for_timeout(80)

        # Toggle Hero lighting: Ember -> Light -> Ember
        light_btn = page.locator('[aria-label="Hero lighting"] button', has_text="Light")
        ember_btn = page.locator('[aria-label="Hero lighting"] button', has_text="Ember")
        light_btn.click()
        page.wait_for_timeout(80)
        after_light = page.evaluate(
            """() => ({
              theme: document.documentElement.getAttribute('data-theme'),
              light: document.querySelector('section.orb-landing')?.getAttribute('data-light'),
            })"""
        )
        assert after_light["theme"] == "light" and after_light["light"] == "light", (
            f"Light theme toggle failed: {after_light}"
        )
        ember_btn.click()
        page.wait_for_timeout(80)
        after_ember = page.evaluate(
            """() => ({
              theme: document.documentElement.getAttribute('data-theme'),
              light: document.querySelector('section.orb-landing')?.getAttribute('data-light'),
            })"""
        )
        assert after_ember["theme"] == "ember" and after_ember["light"] == "ember", (
            f"Ember theme toggle failed: {after_ember}"
        )

        # Settlement rail interactive tabs
        rail_tabs = page.locator('[role="tablist"][aria-label="Select settlement rail"] [role="tab"]')
        rail_count = rail_tabs.count()
        assert rail_count == 3, f"Expected 3 settlement rail tabs, found {rail_count}"
        for idx in range(rail_count):
            tab = rail_tabs.nth(idx)
            tab.click()
            page.wait_for_timeout(50)
            assert tab.get_attribute("aria-selected") == "true", (
                f"Rail tab {idx} failed to activate on click"
            )

        # Transfer stages switcher interactive tabs
        stage_tabs = page.locator('[role="tablist"][aria-label="Transfer stages switcher"] [role="tab"]')
        if stage_tabs.count() > 0:
            last_idx = stage_tabs.count() - 1
            stage_tabs.nth(last_idx).click()
            page.wait_for_timeout(50)
            assert stage_tabs.nth(last_idx).get_attribute("aria-selected") == "true", (
                "Transfer stage tab failed to activate"
            )

        # Role tabs interactive check
        role_tabs = page.locator('[role="tablist"][aria-label="Roles"] [role="tab"]')
        if role_tabs.count() > 1:
            role_tabs.nth(1).click()
            page.wait_for_timeout(50)
            assert role_tabs.nth(1).get_attribute("aria-selected") == "true", (
                "Role tab failed to activate"
            )

        # Interactive /app/policies & /app/transfers/new route & dust checks
        page.goto(f"{base_url}/app/policies", wait_until="domcontentloaded", timeout=30000)
        page.wait_for_timeout(120)
        assert page.locator("#pol-sim-gross").count() == 1, "Policies simulation input missing"
        assert "Simulation" in page.inner_text("main"), "Policies simulation section missing"

        page.goto(f"{base_url}/app/transfers/new", wait_until="domcontentloaded", timeout=30000)
        page.wait_for_timeout(120)
        route_options = page.locator("#nt-route option").all_text_contents()
        assert any("cctp-sepolia-stellar-usdc-v1" in opt for opt in route_options), (
            f"Missing inbound CCTP route option in TransferForm: {route_options}"
        )
        page.fill("#nt-gross", "10000001")
        page.wait_for_timeout(60)
        assert "seventh-digit dust" in page.inner_text("main"), (
            "Seventh-digit dust guard warning did not render interactively"
        )

        print("[PASS] Home + /app interactive suite (assets, Ember/Light toggle, rail/stage/role tabs, policies, new transfer)", flush=True)
    finally:
        context.close()


def main() -> int:
    parser = argparse.ArgumentParser(description="Orbitra Playwright E2E verifier")
    parser.add_argument("--base-url", required=True)
    args = parser.parse_args()
    base_url = args.base_url.rstrip("/")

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

            run_home_interactions(browser, base_url)
        finally:
            browser.close()

    print(
        f"Playwright E2E verified: {len(ALL_ROUTES)} routes x 2 viewports + interactive hero/rail controls + {len(ASSET_PATHS)} SVG brand assets",
        flush=True,
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
