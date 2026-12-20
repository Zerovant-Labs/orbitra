"use client";

import dynamic from "next/dynamic";
import { useEffect, useState } from "react";
import { WalletTopTrigger } from "./wallet-top-trigger";
import type {
  OrbitraWalletController,
  WalletScope,
} from "../wallet-controller";

const WALLET_CHOICE_STORAGE_NAME = "orbitra.wallet.choice.v1";

const LazyPublicWalletDialog = dynamic(
  () => import("../components/wallet-panel").then((m) => m.GlobalWalletPickerDialog),
  { ssr: false }
);

function hasPersistedChoiceFlag(): boolean {
  if (typeof window === "undefined") return false;
  try {
    return window.localStorage.getItem(WALLET_CHOICE_STORAGE_NAME) !== null;
  } catch {
    return false;
  }
}

export function PublicWalletCorner() {
  const [open, setOpen] = useState(false);
  const [shouldAttach, setShouldAttach] = useState(false);
  const [loadedCtrl, setLoadedCtrl] = useState<OrbitraWalletController | null>(null);
  const [scope, setScope] = useState<WalletScope | null>(null);

  useEffect(() => {
    if (open || hasPersistedChoiceFlag()) {
      setShouldAttach(true);
      return;
    }
    // Also attach immediately if /app already created the shared browser controller in this SPA session.
    void import("../wallet-controller").then(({ peekSharedWalletController }) => {
      if (peekSharedWalletController()) {
        setShouldAttach(true);
      }
    });
  }, [open]);

  useEffect(() => {
    if (!shouldAttach) return;
    let active = true;
    let unsub: (() => void) | null = null;
    void import("../wallet-controller").then(async ({ ensureSharedWalletInitialized }) => {
      if (!active) return;
      const shared = await ensureSharedWalletInitialized();
      if (!active) return;
      setLoadedCtrl(shared);
      setScope(shared.getSnapshot().activeScope);
      unsub = shared.subscribe((snap) => {
        if (active) setScope(snap.activeScope);
      });
    });
    return () => {
      active = false;
      unsub?.();
      unsub = null;
    };
  }, [shouldAttach]);

  return (
    <>
      <WalletTopTrigger
        compact
        connected={Boolean(scope)}
        address={scope?.address}
        networkId={scope?.networkId}
        networkMatched={scope?.networkMatched ?? true}
        onClick={() => {
          setShouldAttach(true);
          setOpen(true);
        }}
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
