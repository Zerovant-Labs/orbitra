"use client";

import { useState } from "react";
import { EMPTY_STATE_COPY, FIXTURE_IDS, TOAST_COPY, buildReportSnapshot, useTreasury } from "../../client";
import { AppFrame, GuardedNotice } from "../app-shell";
import { Asset, Button, Card, Empty, Icon, Stat, Table, Toolbar, ToolbarSpacer, Pill } from "../primitives";

function downloadJsonSnapshot(filename: string, payload: unknown, onDone: () => void) {
  try {
    const json = JSON.stringify(payload, null, 2);
    const blob = new Blob([json], { type: "application/json;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = filename;
    document.body.appendChild(anchor);
    anchor.click();
    anchor.remove();
    URL.revokeObjectURL(url);
  } catch {
    // Non-DOM fallback
  } finally {
    onDone();
  }
}

// Full asset identifiers are too long for tabs on small screens; the full value stays in the title and table.
function shortAsset(asset: string) {
  const symbol = asset === FIXTURE_IDS.usdcSepoliaAsset ? "USDC" : ["USDC", "ORBLZ", "ORBAX"].find((s) => asset.includes(s));
  if (asset.startsWith("eip155:")) return `${symbol ?? "Token"} · Sepolia`;
  return symbol ? `${symbol} · Stellar` : asset;
}

export function LedgerView() {
  const { state, guard, setToast } = useTreasury();
  const entries = state.ledger.filter((e) => e.treasuryId === state.activeTreasuryId);
  const reportGuard = guard("reports", { isWrite: false });
  const empty = state.simulatedState === "empty" || entries.length === 0;

  const assets = Array.from(new Set(entries.map((e) => e.asset)));
  const [picked, setPicked] = useState<string | null>(null);
  const active = picked && assets.includes(picked) ? picked : assets[0] ?? null;
  const shown = active ? entries.filter((e) => e.asset === active) : [];
  const exportButton = (
    <Button
      variant="primary"
      disabled={!reportGuard.allowed}
      onClick={() =>
        downloadJsonSnapshot("orbitra-ledger-report.json", buildReportSnapshot(state), () =>
          setToast(TOAST_COPY.downloaded)
        )
      }
    >
      <Icon name="download" size={15} /> Download report
    </Button>
  );

  return (
    <AppFrame title="Reconciliation" description="Compare actual movements and fees in each asset.">
      <div className="stack">
        <GuardedNotice guardResult={reportGuard} />

        <section aria-labelledby="led-asset-h" className="stack">
          <Toolbar>
            <h2 id="led-asset-h" className="field-label" style={{ margin: 0 }}>Asset</h2>
            {assets.length > 0 ? (
              <div className="tabs" role="group" aria-label="Ledger asset">
                {assets.map((a) => (
                  <button
                    key={a}
                    type="button"
                    className="tab"
                    aria-pressed={a === active}
                    title={a}
                    onClick={() => setPicked(a)}
                  >
                    {shortAsset(a)}
                  </button>
                ))}
              </div>
            ) : null}
            <ToolbarSpacer />
            <span className="small">Postings remain isolated per asset. Balances never combine currencies.</span>
          </Toolbar>
        </section>

        <h4 style={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)", whiteSpace: "nowrap" }}>Totals</h4>
        <div className="grid g3" aria-labelledby="led-totals-h">
          <Stat
            label={<span id="led-totals-h">Snapshot entries</span>}
            value={shown.length}
            foot={active ? `${shortAsset(active)} postings` : "No postings"}
            icon="ledger"
          />
        </div>

        <Card className="flush table-card" aria-labelledby="led-entries-h">
          <div className="card-heading">
            <h3 id="led-entries-h">Entries</h3>
          </div>
          {empty ? (
            <Empty title="No ledger entries" description={EMPTY_STATE_COPY.ledger} icon="ledger" />
          ) : (
            <Table
              label="Ledger postings"
              heads={["Asset", "Debit", "Credit", "Amount", "Occurred at"]}
              rows={shown.map((entry) => [
                <Asset key="a" symbol={entry.asset} />,
                entry.debit,
                entry.credit,
                <span key="n" className="num">{entry.amount}</span>,
                <span key="t" className="num">{entry.occurredAt}</span>,
              ])}
            />
          )}
        </Card>

        <Card aria-labelledby="led-disc-h">
          <div className="card-heading"><h3 id="led-disc-h">Discrepancies</h3></div>
          <p className="small">This view does not compute discrepancies. Compare these postings with chain evidence before relying on them.</p>
        </Card>

        <Card aria-labelledby="led-exp-h">
          <div className="card-heading"><h3 id="led-exp-h">Export</h3></div>
          <p className="small">Download a private report for this treasury. Store it securely.</p>
          <div className="flex wraprow" style={{ marginTop: 15 }}>{exportButton}</div>
        </Card>
      </div>
    </AppFrame>
  );
}
