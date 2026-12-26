/**
 * Pre-hydration theme bootstrap. Runs before first paint so the stored
 * 'orbitra-hero-light' (or legacy 'orb-theme') value (default "light") is applied without a flash.
 */
const THEME_BOOTSTRAP =
  "try{var t=localStorage.getItem('orbitra-hero-light')||localStorage.getItem('orb-theme');document.documentElement.dataset.theme=(t==='ember')?'ember':'light'}catch(e){document.documentElement.dataset.theme='light'}";

export function ThemeScript() {
  return <script dangerouslySetInnerHTML={{ __html: THEME_BOOTSTRAP }} />;
}
