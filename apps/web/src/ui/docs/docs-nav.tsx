import { Fragment } from "react";
import Link from "next/link";
import type { DocSpec } from "../../docs";

export interface NavGroup {
  id: string;
  title: string;
  entries: readonly DocSpec[];
}

/** Reference docs sidebar: nav-label group headings and navitem links, canonical order preserved. */
export function DocsNav({ groups, currentId, label: _label }: { groups: readonly NavGroup[]; currentId: string; label: string }) {
  return (
    <>
      {groups.map((group) => (
        <Fragment key={group.id}>
          <div className="nav-label">{group.title}</div>
          {group.entries.map((item) => (
            <Link
              key={item.id}
              href={item.href}
              className={item.id === currentId ? "navitem active" : "navitem"}
              aria-current={item.id === currentId ? "page" : undefined}
            >
              {item.title}
            </Link>
          ))}
        </Fragment>
      ))}
    </>
  );
}
