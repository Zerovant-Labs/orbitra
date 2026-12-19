/**
 * Pre-hydration theme bootstrap. Runs before first paint so the stored
 * 'orb-theme' value (default "dark") is applied without a flash.
 */
const THEME_BOOTSTRAP =
  "try{var t=localStorage.getItem('orb-theme');document.documentElement.dataset.theme=(t==='light'||t==='dark')?t:'dark'}catch(e){document.documentElement.dataset.theme='dark'}";

export function ThemeScript() {
  return <script dangerouslySetInnerHTML={{ __html: THEME_BOOTSTRAP }} />;
}
