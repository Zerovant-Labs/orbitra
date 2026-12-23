"use client";

import { useEffect, useState } from "react";
import { FIXTURE_IDS, useTreasury } from "../../client";
import { fieldEntry, pickAsset, shownValue, type FieldEntry } from "./environment-asset";

export type AssetKey = "usdcStellar" | "usdcSepolia" | "orblz" | "orbax";

const LOCAL_ASSET_IDS: Record<AssetKey, string> = {
  usdcStellar: FIXTURE_IDS.usdcStellarAsset,
  usdcSepolia: FIXTURE_IDS.usdcSepoliaAsset,
  orblz: FIXTURE_IDS.orblzAsset,
  orbax: FIXTURE_IDS.orbaxAsset,
};

const UNCONFIRMED: Record<AssetKey, string> = { usdcStellar: "", usdcSepolia: "", orblz: "", orbax: "" };

export const UNCONFIRMED_ASSET_TEXT = "This environment has not listed this asset, so writes that use it are off. Reload to retry.";

/** Asset identifiers for writes: LOCAL fixtures, otherwise only what /api/v1/assets lists ("" while unknown). */
export function useAssetIds(): Record<AssetKey, string> {
  const { state, getSessionClient } = useTreasury();
  const [listed, setListed] = useState(UNCONFIRMED);
  useEffect(() => {
    let live = true;
    setListed(UNCONFIRMED);
    if (state.mode !== "LOCAL") {
      getSessionClient()
        ?.requestJson<{ items: unknown }>("GET", "/api/v1/assets")
        .then(({ data }) => {
          const id = (network: string, symbol: string) => pickAsset(data.items, network, symbol)?.id ?? "";
          if (live) {
            setListed({
              usdcStellar: id("stellar:testnet", "USDC"),
              usdcSepolia: id("eip155:11155111", "USDC"),
              orblz: id("stellar:testnet", "ORBLZ"),
              orbax: id("stellar:testnet", "ORBAX"),
            });
          }
        })
        .catch(() => {});
    }
    return () => {
      live = false;
    };
  }, [getSessionClient, state.mode, state.sessionAuthenticated]);
  return state.mode === "LOCAL" ? LOCAL_ASSET_IDS : listed;
}

/** A field that shows a fixture only while LOCAL, so it cannot outlive a late switch to TESTNET. */
export function useLocalDefault(
  mode: string,
  localValue: string,
  otherwise = "",
): [string, (next: string | ((current: string) => string)) => void] {
  const [initialOtherwise] = useState(otherwise);
  const [typed, setTyped] = useState<FieldEntry | null>(null);
  const fallback = mode === "LOCAL" ? localValue : initialOtherwise;
  const set = (next: string | ((current: string) => string)) =>
    setTyped((previous) => {
      const value = typeof next === "function" ? next(shownValue(mode, previous, fallback)) : next;
      if (typeof next === "function" && previous === null && value === fallback) return null;
      return fieldEntry(mode, value, Object.values(FIXTURE_IDS));
    });
  return [shownValue(mode, typed, fallback), set];
}
