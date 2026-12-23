"use client";

import Link from "next/link";
import { canRoleSatisfyPermission, useTreasury } from "../../client";
import { APP_NAV_GROUPS, AppFrame } from "../app-shell";
import { Icon, Pill } from "../primitives";

const slug = (label: string) => label.toLowerCase().replace(/\W+/g, "-");
const MORE = APP_NAV_GROUPS.filter((g) => g.icon);

/** Overview panel: one card per sidebar group that starts collapsed. */
export function FeatureGroups() {
  return (
    <section aria-labelledby="more-tools" style={{ marginTop: 24 }}>
      <h2 id="more-tools" style={{ fontSize: 18, marginBottom: 12 }}>More tools</h2>
      <div className="grid g4">
        {MORE.map((g) => (
          <Link key={g.label} className="card" href={`/app/features#${slug(g.label)}`}>
            <div className="between">
              <span className="flex"><Icon name={g.icon!} /> <b>{g.label}</b></span>
              <Pill tone="brand">{g.items.length}</Pill>
            </div>
            <p className="small" style={{ marginTop: 8 }}>{g.items.map((i) => i.label).join(", ")}</p>
          </Link>
        ))}
      </div>
    </section>
  );
}

export function FeaturesView() {
  const { state } = useTreasury();
  return (
    <AppFrame title="All features" description="Every screen in the workspace and what it does." requireMembership={false}>
      <div className="stack">
        {APP_NAV_GROUPS.map((group) => (
          <section key={group.label} id={slug(group.label)} aria-label={group.label}>
            <h2 style={{ fontSize: 18, marginBottom: 12 }}>{group.label}</h2>
            <div className="grid g3">
              {group.items.filter((i) => i.href !== "/app/features").map((item) => {
                const allowed = canRoleSatisfyPermission(state.role, item.permission);
                const body = (
                  <>
                    <span className="flex"><Icon name={item.icon} /> <b>{item.label}</b></span>
                    <p className="small" style={{ marginTop: 8 }}>{item.desc}</p>
                    {allowed ? null : <p className="small">Not available to role {state.role}.</p>}
                  </>
                );
                return allowed ? (
                  <Link key={item.href} className="card" href={item.href}>{body}</Link>
                ) : (
                  <div key={item.href} className="card" aria-disabled="true">{body}</div>
                );
              })}
            </div>
          </section>
        ))}
      </div>
    </AppFrame>
  );
}
