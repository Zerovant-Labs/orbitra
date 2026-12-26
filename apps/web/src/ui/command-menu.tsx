"use client";

/* Cmd/Ctrl+K page search, ported from the reference's "route map" dialog. */

import { useRouter } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import { Icon } from "./home/icon";

export interface CommandSection {
  title: string;
  links: readonly { label: string; href: string }[];
}

const OPEN_EVENT = "orb:command-menu";

export function openCommandMenu() {
  window.dispatchEvent(new Event(OPEN_EVENT));
}

export function CommandMenu({ sections }: { sections: readonly CommandSection[] }) {
  const router = useRouter();
  const dialogRef = useRef<HTMLDialogElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);

  const needle = query.trim().toLowerCase();
  // A page listed in two sections shows once: option ids are built from the href.
  const seen = new Set<string>();
  const found = sections
    .map((s) => ({
      ...s,
      links: s.links.filter((l) => !seen.has(l.href) && `${l.label} ${l.href}`.toLowerCase().includes(needle) && seen.add(l.href)),
    }))
    .filter((s) => s.links.length);
  const flat = found.flatMap((s) => s.links);
  const active = flat[Math.min(index, flat.length - 1)];

  const close = () => dialogRef.current?.close();
  const go = (href: string) => {
    close();
    router.push(href);
  };

  useEffect(() => {
    const open = () => {
      const d = dialogRef.current;
      if (!d || d.open) return;
      // Never cover another modal (e.g. a wallet confirmation).
      if (document.querySelector("dialog[open], [aria-modal='true']")) return;
      setQuery("");
      setIndex(0);
      d.showModal();
      inputRef.current?.focus();
    };
    const onKey = (e: KeyboardEvent) => {
      if (!(e.metaKey || e.ctrlKey) || e.altKey || e.shiftKey || e.key.toLowerCase() !== "k") return;
      e.preventDefault();
      if (dialogRef.current?.open) dialogRef.current.close();
      else open();
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener(OPEN_EVENT, open);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener(OPEN_EVENT, open);
    };
  }, []);

  useEffect(() => {
    dialogRef.current?.querySelector("[aria-selected='true']")?.scrollIntoView({ block: "nearest" });
  }, [index, query]);

  return (
    <dialog
      ref={dialogRef}
      id="command-menu"
      aria-labelledby="command-menu-title"
      onClick={(e) => {
        if (e.target === dialogRef.current) close();
      }}
    >
      <div className="dialog-head between">
        <h3 id="command-menu-title">Search Tallyrail</h3>
        <button type="button" className="btn icon ghost" aria-label="Close search" onClick={close}>
          <Icon name="close" size={18} />
        </button>
      </div>
      <div className="dialog-body" data-lenis-prevent="">
        <input
          ref={inputRef}
          type="search"
          role="combobox"
          aria-expanded="true"
          aria-controls="command-menu-list"
          aria-activedescendant={active ? `cmd-${active.href}` : undefined}
          aria-label="Search by name or path"
          placeholder="Find a page…"
          autoComplete="off"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setIndex(0);
          }}
          onKeyDown={(e) => {
            if (!flat.length) return;
            if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              const step = e.key === "ArrowDown" ? 1 : -1;
              setIndex((i) => (Math.min(i, flat.length - 1) + step + flat.length) % flat.length);
            } else if (e.key === "Enter" && active) {
              e.preventDefault();
              go(active.href);
            }
          }}
        />
        <div id="command-menu-list" role="listbox" aria-label="Pages">
          {found.map((s) => (
            <div key={s.title} role="group" aria-label={s.title}>
              <div className="nav-label" style={{ marginTop: 14 }}>{s.title}</div>
              <div className="route-list">
                {s.links.map((l) => (
                  <a
                    key={l.href}
                    id={`cmd-${l.href}`}
                    href={l.href}
                    role="option"
                    aria-selected={l === active}
                    onMouseMove={() => setIndex(flat.indexOf(l))}
                    onClick={(e) => {
                      if (e.metaKey || e.ctrlKey || e.shiftKey) return;
                      e.preventDefault();
                      go(l.href);
                    }}
                  >
                    <span>{l.label}</span>
                    <code>{l.href}</code>
                  </a>
                ))}
              </div>
            </div>
          ))}
          {flat.length ? null : <p className="small" style={{ marginTop: 14 }}>No matching pages.</p>}
        </div>
      </div>
    </dialog>
  );
}
