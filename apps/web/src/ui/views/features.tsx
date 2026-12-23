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
        {APP_NAV_GROUPS.map((group) => (
          <section key={group.label} id={slug(group.label)} aria-label={group.label}>
            <h2>{group.label}</h2>
            <ul>
              {group.items.filter((i) => i.href !== "/app/features").map((item) => {
                const allowed = canRoleSatisfyPermission(state.role, item.permission);
                const body = (
                  <>
                    <Icon name={item.icon} size={16} />
                    <span>
                      <b>{item.label}</b>
                      <small>{allowed ? item.desc : `Not available to role ${state.role}.`}</small>
                    </span>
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
        ))}
      </div>
    </AppFrame>
  );
}
