/**
 * Pre-hydration theme bootstrap. Runs before first paint so the stored
 * 'orbitra-hero-light' (or legacy 'orb-theme') value (default "ember") is applied without a flash.
 */
const THEME_BOOTSTRAP =
  "try{var t=localStorage.getItem('orbitra-hero-light')||localStorage.getItem('orb-theme');document.documentElement.dataset.theme=(t==='light')?'light':'ember'}catch(e){document.documentElement.dataset.theme='ember'}";

export function ThemeScript() {
  return <script dangerouslySetInnerHTML={{ __html: THEME_BOOTSTRAP }} />;
}
