"use client";

import dynamic from "next/dynamic";
import { useEffect, useRef, useState } from "react";
import { WalletTopTrigger } from "./wallet-top-trigger";
import type { OrbitraWalletController, WalletScope } from "../wallet-controller";

const LazyPublicWalletDialog = dynamic(
  () => import("../components/wallet-panel").then((m) => m.GlobalWalletPickerDialog),
  { ssr: false }
);

export function PublicWalletCorner() {
  const [open, setOpen] = useState(false);
  const ctrlRef = useRef<OrbitraWalletController | null>(null);
  const unsubRef = useRef<(() => void) | null>(null);
  const [loadedCtrl, setLoadedCtrl] = useState<OrbitraWalletController | null>(null);
  const [scope, setScope] = useState<WalletScope | null>(null);

  useEffect(() => {
    if (!open || ctrlRef.current) return;
    let active = true;
    void import("../wallet-controller").then(async ({ OrbitraWalletController: Ctrl }) => {
      if (!active || ctrlRef.current) return;
      const created = new Ctrl();
      ctrlRef.current = created;
      setLoadedCtrl(created);
      unsubRef.current = created.subscribe((snap) => {
        setScope(snap.activeScope);
      });
      await created.init();
    });
    return () => {
      active = false;
    };
  }, [open]);

  useEffect(() => {
    return () => {
      unsubRef.current?.();
      unsubRef.current = null;
      ctrlRef.current?.dispose();
      ctrlRef.current = null;
    };
  }, []);

  return (
    <>
      <WalletTopTrigger
        compact
        connected={Boolean(scope)}
        address={scope?.address}
        networkId={scope?.networkId}
        networkMatched={scope?.networkMatched ?? true}
        onClick={() => setOpen(true)}
      />
      {open ? (
        <LazyPublicWalletDialog
          open={open}
          onClose={() => setOpen(false)}
          controller={loadedCtrl}
        />
      ) : null}
    </>
  );
}
