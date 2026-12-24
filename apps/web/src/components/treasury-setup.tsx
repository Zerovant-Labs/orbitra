"use client";

import { useCallback, useEffect, useState } from "react";
import { useTreasury } from "../client";
import { fundTreasury, readTreasurySetup, usdcToAtomic, type RailStatus } from "../treasury-setup";
import { STELLAR_TESTNET_PASSPHRASE } from "../wallet-controller";
import { Button, Card, CardHead, Kv, Pill } from "../ui/primitives";

export function TreasurySetup() {
  const { state, activeTreasury, walletController } = useTreasury();
  const [status, setStatus] = useState<RailStatus | null>(null);
  const [amount, setAmount] = useState("5");
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState(false);
  const scope = walletController?.getSnapshot().activeScope;
  const wallet = scope?.ecosystem === "stellar" && scope.networkMatched ? scope.address : "";
  const treasury = activeTreasury?.contract ?? "";
  const epoch = activeTreasury?.epoch ?? "";
  const live = state.mode === "TESTNET";

  const refresh = useCallback(async () => {
    setStatus(null);
    if (!live || !wallet || !treasury) return;
    try {
      setStatus(await readTreasurySetup(wallet, treasury, epoch));
    } catch (err) {
      setNote((err as Error).message);
    }
  }, [live, wallet, treasury, epoch]);
  useEffect(() => void refresh(), [refresh]);

  if (!live || !activeTreasury) return null;

  const sign = async (xdr: string) =>
    (await walletController!.signStellarXdr(xdr, STELLAR_TESTNET_PASSPHRASE)).signedTxXdr;
  const act = async (work: () => Promise<string>) => {
    setBusy(true);
    try {
      const done = await work();
      await refresh();
      setNote(done);
    } catch (err) {
      setNote((err as Error).message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Card aria-labelledby="tr-setup-h">
      <CardHead
        title={<span id="tr-setup-h">Dispatch setup</span>}
        action={
          status ? <Pill tone={status.ready ? "success" : "warn"}>{status.ready ? "Rail ready" : "Setup required"}</Pill> : null
        }
      />
      <div className="stack">
        <p className="desc">A treasury needs its own CCTP rail and holds the testnet USDC it sends.</p>
        {!wallet ? <p className="small">Connect a Stellar testnet wallet to check and set up.</p> : null}
        {status && !status.ready ? (
          <div className="stack">
            <p className="small">
              Funding and dispatch are blocked: this treasury has no CCTP rail with its own Sepolia vault. An
              operator sets one up from the repository, then reload this page.
            </p>
            <code className="mono small">
              CONFIRM_LIVE_TESTNET=1 scripts/testnet/wire-cctp-rail.sh {treasury} &lt;admin-identity&gt; {epoch}
            </code>
          </div>
        ) : null}
        {status ? (
          <Kv label="Treasury USDC balance">{(Number(status.balance) / 1e7).toFixed(7)}</Kv>
        ) : null}
        <div className="flex wraprow">
          <label className="flex">
            USDC amount
            <input inputMode="decimal" value={amount} onChange={(e) => setAmount(e.target.value)} />
          </label>
          <Button
            disabled={busy || !status?.ready}
            onClick={() =>
              void act(async () => {
                const hash = await fundTreasury(wallet, treasury, usdcToAtomic(amount), sign);
                return `Treasury funded. Transaction ${hash}.`;
              })
            }
          >
            Fund treasury
          </Button>
        </div>
        <p className="small" role="status">{note}</p>
      </div>
    </Card>
  );
}
