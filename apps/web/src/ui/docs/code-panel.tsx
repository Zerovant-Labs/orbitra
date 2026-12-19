"use client";

import { useState, type ReactNode } from "react";
import { Icon } from "../primitives";

/** Reference .code-panel for docs articles; children carry server-side highlighted tokens. */
export function DocsCodePanel({ code, language, children }: { code: string; language: string; children?: ReactNode }) {
  const [copied, setCopied] = useState(false);
  async function copy() {
    try {
      await navigator.clipboard?.writeText(code);
    } catch {
      /* clipboard unavailable: still acknowledge locally */
    }
    setCopied(true);
    window.setTimeout(() => setCopied(false), 2000);
  }
  return (
    <div className="code-panel">
      <div className="code-head">
        <span>{language}</span>
        <button type="button" className="btn s" aria-label="Copy snippet" onClick={copy}>
          <Icon name="copy" size={14} /> {copied ? "Copied" : "Copy"}
        </button>
      </div>
      <pre tabIndex={0}>
        <code>{children ?? code}</code>
      </pre>
    </div>
  );
}
