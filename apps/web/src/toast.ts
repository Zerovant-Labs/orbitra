/** A failure as the toast shows it: what went wrong, then what to do next. */
export function failureText(err: unknown, fallback: string): string {
  const e = err as { message?: string; displayMessage?: string; nextStep?: string } | null;
  return e?.nextStep ? `${e.displayMessage ?? e.message} ${e.nextStep}` : fallback;
}

const DONE = [
  "Copied.",
  "Request recorded.",
  "Wallet disconnected.",
  "Report downloaded.",
  "Preferences saved.",
  "Connected ",
  "Local fixture wallet connected.",
  "Authenticated session for ",
];

/** Anything not known to be a success is shown as an error, which stays until dismissed. */
export const toastTone = (message: string): "success" | "error" => (DONE.some((start) => message.startsWith(start)) ? "success" : "error");
