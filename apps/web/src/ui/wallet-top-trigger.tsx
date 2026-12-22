"use client";

import { Icon } from "./primitives";

function shortAddr(addr: string): string {
  const trimmed = addr.trim();
  if (trimmed.length <= 13) return trimmed;
  return `${trimmed.slice(0, 6)}...${trimmed.slice(-4)}`;
}

export function WalletTopTrigger({
  connected,
  address,
  networkId,
  networkMatched = true,
  compact = false,
  onClick,
}: {
  connected: boolean;
  address?: string;
  networkId?: string;
  networkMatched?: boolean;
  compact?: boolean;
  onClick: () => void;
}) {
  const stateCls = connected
    ? networkMatched
      ? "is-connected"
      : "is-wrong"
    : "";
  const netLabel =
    networkId === "eip155:11155111"
      ? "Sepolia"
      : networkId === "stellar:testnet"
        ? "Stellar"
        : "";

  return (
    <button
      type="button"
      className={`wallet-top-trigger ${stateCls} ${compact ? "is-compact" : ""}`.trim()}
      onClick={onClick}
      data-testid="top-left-wallet-picker"
      title={connected && address ? `${address} (${networkId ?? "testnet"})` : "Connect Stellar or Sepolia wallet"}
      aria-label={connected && address ? `Wallet ${shortAddr(address)} ${netLabel}${networkMatched ? "" : ", wrong network"}` : "Connect wallet"}
    >
      <span className="wallet-dot" aria-hidden="true" />
      <Icon name="wallet" size={14} />
      <span>{connected && address ? shortAddr(address) : "Connect wallet"}</span>
      {connected && netLabel ? <span className="wallet-net-tag">{netLabel}</span> : null}
    </button>
  );
}
