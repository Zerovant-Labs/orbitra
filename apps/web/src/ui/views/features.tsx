"use client";

import Link from "next/link";
import { canRoleSatisfyPermission, useTreasury } from "../../client";
import { APP_NAV_GROUPS, AppFrame } from "../app-shell";
import { Icon } from "../primitives";

const slug = (label: string) => label.toLowerCase().replace(/\W+/g, "-");
const MORE = APP_NAV_GROUPS.filter((g) => g.icon);

/** Overview strip: the sidebar groups that start collapsed, one link each. */
export function FeatureGroups() {
  return (
    <nav aria-label="More tools" className="flex wraprow feature-strip">
      <b>More tools</b>
      {MORE.map((g) => (
        <Link key={g.label} className="btn s" href={`/app/features#${slug(g.label)}`}>
          <Icon name={g.icon!} size={14} /> {g.label} ({g.items.length})
        </Link>
      ))}
    </nav>
  );
}

export function FeaturesView() {
  const { state } = useTreasury();
  return (
    <AppFrame title="All features" description="Every screen in the workspace and what it does." requireMembership={false}>
      <div className="feature-index">
        {APP_NAV_GROUPS.map((group) => {
          const items = group.items.filter((i) => i.href !== "/app/features");
          return (
            <section key={group.label} id={slug(group.label)} aria-labelledby={`fg-${slug(group.label)}`}>
              <header>
                <span className="feature-badge" aria-hidden="true"><Icon name={group.icon ?? items[0]!.icon} size={15} /></span>
                <h2 id={`fg-${slug(group.label)}`}>{group.label}</h2>
                <span className="feature-count">{items.length}</span>
              </header>
              <ul>
                {items.map((item) => {
                  const allowed = canRoleSatisfyPermission(state.role, item.permission);
                  const body = (
                    <>
                      <span className="feature-icon" aria-hidden="true"><Icon name={item.icon} size={15} /></span>
                      <span>
                        <b>{item.label}</b>
                        <small>{allowed ? item.desc : `Not available to role ${state.role}.`}</small>
                      </span>
                      {allowed ? <span className="feature-go" aria-hidden="true">{"\u2192"}</span> : null}
                    </>
                  );
                  return (
                    <li key={item.href}>
                      {allowed ? <Link href={item.href}>{body}</Link> : <span aria-disabled="true">{body}</span>}
                    </li>
                  );
                })}
              </ul>
            </section>
          );
        })}
      </div>
    </AppFrame>
  );
}
