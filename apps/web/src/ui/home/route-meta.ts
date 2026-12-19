/** Presentation metadata for the four directed testnet routes (display only; evidence comes from getCanonicalRoutes). */
export interface RouteMeta {
  id: string;
  provider: string;
  symbol: string;
  from: string;
  to: string;
  ids: string;
  precision: string;
  op: string;
  recovery: string;
  proof: string;
  trust: string;
  doc: string;
  vault: boolean;
}

export const ROUTE_META: readonly RouteMeta[] = [
  {
    id: "cctp-stellar-sepolia-usdc-v1",
    provider: "Circle CCTP V2",
    symbol: "USDC",
    from: "Stellar",
    to: "Sepolia",
    ids: "Domain 27 \u2192 0",
    precision: "7 \u2192 6",
    op: "Transfer + reference deposit",
    recovery: "Beneficiary vault claim",
    proof: "Nonce, mint receipt, USDC delta and funded claim",
    trust: "Circle attesters and USDC issuer",
    doc: "/docs/integrations/cctp",
    vault: true,
  },
  {
    id: "cctp-sepolia-stellar-usdc-v1",
    provider: "Circle CCTP V2",
    symbol: "USDC",
    from: "Sepolia",
    to: "Stellar",
    ids: "Domain 0 \u2192 27",
    precision: "6 \u2192 7",
    op: "Direct credit",
    recovery: "None \u2014 final mint",
    proof: "Nonce, mint_and_forward and SAC delta",
    trust: "Circle attesters and USDC issuer",
    doc: "/docs/integrations/cctp",
    vault: false,
  },
  {
    id: "oft-stellar-sepolia-orblz-v1",
    provider: "LayerZero OFT V2",
    symbol: "ORBLZ",
    from: "Stellar",
    to: "Sepolia",
    ids: "EID 40600 \u2192 40161",
    precision: "7 \u2192 6",
    op: "Direct credit",
    recovery: "None \u2014 final delivery",
    proof: "GUID, PacketDelivered and OFTReceived delta",
    trust: "Configured DVNs, OFT peers and executor",
    doc: "/docs/integrations/layerzero",
    vault: false,
  },
  {
    id: "its-stellar-sepolia-orbax-v1",
    provider: "Axelar ITS",
    symbol: "ORBAX",
    from: "Stellar",
    to: "Sepolia",
    ids: "stellar-2026-q1-2 \u2192 ethereum-sepolia",
    precision: "6 \u2192 6",
    op: "Direct credit",
    recovery: "None \u2014 final delivery",
    proof: "Command ID, token ID, ITS execution and token delta",
    trust: "Axelar Amplifier, ITS Hub and token managers",
    doc: "/docs/integrations/axelar",
    vault: false,
  },
];
