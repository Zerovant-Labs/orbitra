import type { ReactNode } from "react";
import { BtnLink, Card, PubSub } from "./kit";

export function LegalPage({
  kicker,
  title,
  desc,
  links,
  sections,
  badges,
  aside,
}: {
  kicker: string;
  title: string;
  desc: string;
  links: [string, string][];
  sections: [string, ReactNode][];
  badges?: ReactNode;
  aside?: ReactNode;
}) {
  return (
    <main id="main-content" tabIndex={-1}>
      <PubSub
        kicker={kicker}
        title={title}
        desc={desc}
        badges={badges}
        actions={links.map(([href, label], i) => (
          <BtnLink key={href} href={href} primary={i === 0}>
            {label}
          </BtnLink>
        ))}
      />
      <div className="wrap page-block">
        <div className="grid g2">
          {sections.map(([h, body]) => (
            <Card key={h}>
              <h3>{h}</h3>
              <p style={{ marginTop: 12 }}>{body}</p>
            </Card>
          ))}
        </div>
        {aside}
        <div className="notice-footer">Prototype text for a testnet product. It is not final legal advice.</div>
      </div>
    </main>
  );
}
