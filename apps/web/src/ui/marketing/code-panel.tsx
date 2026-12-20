"use client";

import { useState } from "react";
import { Icon } from "./kit";

export function CodePanel({ code, language }: { code: string; language: string }) {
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
        <button type="button" className="btn s" aria-live="polite" onClick={copy} aria-label="Copy snippet" title={`Copy ${language} snippet`}>
          <Icon name="copy" size={14} /> {copied ? "Copied" : "Copy"}
        </button>
      </div>
      <pre tabIndex={0}>
        <code>{code}</code>
      </pre>
    </div>
  );
}
