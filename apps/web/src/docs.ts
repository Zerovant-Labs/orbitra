import fs from "node:fs";
import path from "node:path";
import { createElement, Fragment, type ReactNode } from "react";
import type { components } from "@orbitra/generated-types";

export type RouteCapability = components["schemas"]["RouteCapability"];
export type EvidenceLevel = components["schemas"]["EvidenceLevel"];
export type NetworkId = components["schemas"]["NetworkId"];
export type Mode = components["schemas"]["Mode"];

export const API_VERSION = "1.0.0";

export function getOrbitraMode(): Mode {
  return (process.env.ORBITRA_MODE ?? process.env.NEXT_PUBLIC_ORBITRA_MODE) === "TESTNET"
    ? "TESTNET"
    : "LOCAL";
}

export function getCanonicalOrigin(): string {
  const raw =
    process.env.NEXT_PUBLIC_SITE_URL?.trim() ||
    process.env.ORBITRA_ORIGIN?.trim() ||
    (getOrbitraMode() === "TESTNET"
      ? "https://orbitra.79-137-204-191.nip.io"
      : "http://localhost:3000");
  try {
    const parsed = new URL(raw);
    return parsed.origin;
  } catch {
    return getOrbitraMode() === "TESTNET"
      ? "https://orbitra.79-137-204-191.nip.io"
      : "http://localhost:3000";
  }
}

export function getCanonicalUrl(routePath: string): string {
  const origin = getCanonicalOrigin();
  const clean = routePath.startsWith("/") ? routePath : `/${routePath}`;
  return new URL(clean, origin).toString();
}

export const RELEASE_EVIDENCE_PUBLISHED = getOrbitraMode() === "TESTNET";

export const EVIDENCE_BADGE_MAP: Record<
  EvidenceLevel,
  { label: string; tone: "unknown" | "warning" | "success" | "error" }
> = {
  UNVERIFIED: { label: "Unverified", tone: "unknown" },
  DOC_VERIFIED: { label: "Documented", tone: "warning" },
  LIVE_VERIFIED: { label: "Live testnet proof", tone: "success" },
  UNSUPPORTED: { label: "Unsupported", tone: "error" },
};

export interface PublicNavItem {
  label: string;
  href: string;
  isPrimaryAction?: boolean;
}

export const PUBLIC_NAV_ITEMS: readonly PublicNavItem[] = [
  { label: "Product", href: "/product" },
  { label: "How it works", href: "/how-it-works" },
  { label: "Integrations", href: "/integrations" },
  { label: "Developers", href: "/developers" },
  { label: "Docs", href: "/docs" },
  { label: "Security", href: "/security" },
  { label: "Launch testnet app", href: "/app", isPrimaryAction: true },
];

export interface FooterGroup {
  title: string;
  links: readonly { label: string; href: string }[];
}

export const FOOTER_GROUPS: readonly FooterGroup[] = [
  {
    title: "Product",
    links: [
      { label: "Product overview", href: "/product" },
      { label: "How it works", href: "/how-it-works" },
      { label: "Supported routes", href: "/integrations" },
      { label: "Testnet demo", href: "/demo" },
      { label: "Launch testnet app", href: "/app" },
    ],
  },
  {
    title: "Developers",
    links: [
      { label: "Developer portal", href: "/developers" },
      { label: "Documentation", href: "/docs" },
      { label: "API reference", href: "/docs/developers/api-reference" },
      { label: "SDK guide", href: "/docs/developers/sdk" },
    ],
  },
  {
    title: "Transparency",
    links: [
      { label: "Service status", href: "/status" },
      { label: "Security", href: "/security" },
      { label: "Release evidence", href: "/docs/reference/release-evidence" },
      { label: "Route capabilities", href: "/docs/reference/route-capabilities" },
    ],
  },
  {
    title: "Zerovant Labs",
    links: [
      { label: "About Orbitra", href: "/about" },
      { label: "Prototype privacy", href: "/privacy" },
      { label: "Testnet terms", href: "/terms" },
    ],
  },
];

export interface CanonicalRouteEntry {
  capability: RouteCapability;
  provider: string;
  providerIds: string;
  decimals: string;
  precisionRule: string;
  minimumAtomic: string;
  maximumAtomic: string;
  authority: string;
  proofRequirements: string;
  trustModel: string;
  blocker: string;
}

export const CANONICAL_ROUTES: readonly CanonicalRouteEntry[] = [
  {
    capability: {
      route: "cctp-stellar-sepolia-usdc-v1",
      source: "stellar:testnet",
      destination: "eip155:11155111",
      asset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5",
      destinationAsset: "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238",
      actions: ["TRANSFER", "REFERENCE_DEPOSIT"],
      evidence: "DOC_VERIFIED",
      available: false,
      reason: "No published testnet proof yet. Gated on B01 bytecode and live verification.",
      checkedAt: "2026-12-18T12:00:00Z",
    },
    provider: "CCTP_V2",
    providerIds: "Domain 27 -> Domain 0",
    decimals: "7 -> 6",
    precisionRule: "Exact 6 shared decimals, reject 7th-digit dust",
    minimumAtomic: "10",
    maximumAtomic: "20000000",
    authority: "Soroban policy contract",
    proofRequirements: "Nonce, transmitter receipt, USDC delta and Funded",
    trustModel: "Circle attesters and USDC issuer (Standard finality >= 2000)",
    blocker: "B01",
  },
  {
    capability: {
      route: "cctp-sepolia-stellar-usdc-v1",
      source: "eip155:11155111",
      destination: "stellar:testnet",
      asset: "eip155:11155111/erc20/0x1c7d4b196cb0c7b01d743fbc6116a902379c7238",
      destinationAsset: "stellar:testnet/credit/USDC:GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5",
      actions: ["TRANSFER"],
      evidence: "DOC_VERIFIED",
      available: false,
      reason: "No published testnet proof yet. Gated on B01 bytecode and live verification.",
      checkedAt: "2026-12-18T12:00:00Z",
    },
    provider: "CCTP_V2",
    providerIds: "Domain 0 -> Domain 27",
    decimals: "6 -> 7",
    precisionRule: "Exact 6 shared decimals, multiply by 10 inbound",
    minimumAtomic: "1",
    maximumAtomic: "3000000",
    authority: "Assisted EOA funding",
    proofRequirements: "Nonce, mint_and_forward and SAC delta",
    trustModel: "Circle attesters and USDC issuer",
    blocker: "B01",
  },
  {
    capability: {
      route: "oft-stellar-sepolia-orblz-v1",
      source: "stellar:testnet",
      destination: "eip155:11155111",
      asset: "runtime:ORBLZ:SAC",
      destinationAsset: "runtime:ORBLZ:OFT",
      actions: ["TRANSFER"],
      evidence: "UNVERIFIED",
      available: false,
      reason: "No published testnet proof yet. Gated on B02 peer and DVN readiness.",
      checkedAt: "2026-12-18T12:00:00Z",
    },
    provider: "LZ_OFT_V2",
    providerIds: "EID 40600 -> EID 40161",
    decimals: "7 -> 6",
    precisionRule: "Exact 6 shared decimals, reject dust",
    minimumAtomic: "10",
    maximumAtomic: "10000000",
    authority: "Soroban policy contract",
    proofRequirements: "GUID, PacketDelivered and OFTReceived delta",
    trustModel: "Configured DVNs, OFT peers and executor",
    blocker: "B02",
  },
  {
    capability: {
      route: "its-stellar-sepolia-orbax-v1",
      source: "stellar:testnet",
      destination: "eip155:11155111",
      asset: "runtime:ORBAX:ITS",
      destinationAsset: "runtime:ORBAX:ITS",
      actions: ["TRANSFER"],
      evidence: "UNVERIFIED",
      available: false,
      reason: "No published testnet proof yet. Gated on B03 ITS manager and hub verification.",
      checkedAt: "2026-12-18T12:00:00Z",
    },
    provider: "AXELAR_ITS",
    providerIds: "stellar-2026-q1-2 -> ethereum-sepolia",
    decimals: "6 -> 6",
    precisionRule: "Exact 6 shared decimals, reject dust",
    minimumAtomic: "1",
    maximumAtomic: "1000000",
    authority: "Soroban policy contract",
    proofRequirements: "Command ID, token ID, ITS execution and token delta",
    trustModel: "Axelar Amplifier, ITS Hub and token managers",
    blocker: "B03",
  },
];

export interface LiveTestnetContract {
  label: string;
  chain: NetworkId;
  address: string;
  explorerUrl: string;
  detail: string;
}

export interface LiveTestnetProof {
  id: string;
  label: string;
  chain: NetworkId;
  txHash: string;
  explorerUrl: string;
  detail: string;
}

export const LIVE_TESTNET_CONTRACTS: readonly LiveTestnetContract[] = [
  {
    label: "Soroban TreasuryPolicy",
    chain: "stellar:testnet",
    address: "CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ",
    explorerUrl: "https://stellar.expert/explorer/testnet/contract/CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ",
    detail: "Enforces caps, approvals, nonces, and multi-rail cross-contract spend authorization",
  },
  {
    label: "Soroban RailCctp",
    chain: "stellar:testnet",
    address: "CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T",
    explorerUrl: "https://stellar.expert/explorer/testnet/contract/CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T",
    detail: "Encodes ORB1 hooks and invokes Circle TokenMessengerMinter deposit_for_burn_with_hook",
  },
  {
    label: "Soroban RailLayerzero",
    chain: "stellar:testnet",
    address: "CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR",
    explorerUrl: "https://stellar.expert/explorer/testnet/contract/CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR",
    detail: "Quotes CALTBA5S... native fees (800k lzReceive gas), escrows ORBLZ SAC, and sends 3-arg OFT packets",
  },
  {
    label: "Soroban RailAxelar",
    chain: "stellar:testnet",
    address: "CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE",
    explorerUrl: "https://stellar.expert/explorer/testnet/contract/CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE",
    detail: "Encodes SendToHub interchain_transfer payloads, pays XLM gas, and burns ORBAX via CC7LAC4S...",
  },
  {
    label: "Sepolia OrbitraVault",
    chain: "eip155:11155111",
    address: "0x1324eE360C5e0B18fc793DE9712F3266447Da7BA",
    explorerUrl: "https://sepolia.etherscan.io/address/0x1324eE360C5e0B18fc793DE9712F3266447Da7BA",
    detail: "Receives Circle CCTP mints, verifies ORB1 hooks, and segregates reclaimable claim slots",
  },
  {
    label: "Sepolia ReferenceDeposit",
    chain: "eip155:11155111",
    address: "0x2A4951dec50691aCe423b828eDeA7bb190838F7d",
    explorerUrl: "https://sepolia.etherscan.io/address/0x2A4951dec50691aCe423b828eDeA7bb190838F7d",
    detail: "Capped destination deposit target proving both COMPLETED execution and over-cap RECOVERABLE reclaim",
  },
  {
    label: "Sepolia OrbitraTestOFT (ORBLZ)",
    chain: "eip155:11155111",
    address: "0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342",
    explorerUrl: "https://sepolia.etherscan.io/address/0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342",
    detail: "EndpointV2-wired OFT peer minting 6-decimal ORBLZ upon LayerZero Labs DVN + Executor delivery",
  },
  {
    label: "Sepolia ORBAX InterchainToken",
    chain: "eip155:11155111",
    address: "0xd1b6312217c8ce503be60a067a3b70a663941d8a",
    explorerUrl: "https://sepolia.etherscan.io/address/0xd1b6312217c8ce503be60a067a3b70a663941d8a",
    detail: "Canonical Axelar ITS remote InterchainToken paired with Stellar CAI6IJKN... via Axelar Hub",
  },
];

export const LIVE_TESTNET_PROOFS: readonly LiveTestnetProof[] = [
  {
    id: "L01-UPGRADE",
    label: "TreasuryPolicy WASM upgrade & multi-rail wiring",
    chain: "stellar:testnet",
    txHash: "f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2",
    explorerUrl: "https://stellar.expert/explorer/testnet/tx/f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2",
    detail: "Upgraded CBLCH... to WASM 3bfa1d03...4a4f and wired [CCTP, LZ OFT 800k, Axelar ITS] via set_rails e78ed10b...48b2",
  },
  {
    id: "L02-BURN",
    label: "Inbound funding burn (Sepolia -> Stellar)",
    chain: "eip155:11155111",
    txHash: "0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e",
    explorerUrl: "https://sepolia.etherscan.io/tx/0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e",
    detail: "Standard Forwarder burn (domain 0 -> 27) funding TreasuryPolicy with 3.0000000 USDC",
  },
  {
    id: "L02-MINT",
    label: "Inbound Stellar mint_and_forward",
    chain: "stellar:testnet",
    txHash: "3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc",
    explorerUrl: "https://stellar.expert/explorer/testnet/tx/3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc",
    detail: "Credited 3.0000000 test USDC (0 fee) to TreasuryPolicy contract CBLCHD...4AZ",
  },
  {
    id: "L03-DISPATCH",
    label: "Outbound COMPLETED dispatch (1.0000000 USDC)",
    chain: "stellar:testnet",
    txHash: "fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a",
    explorerUrl: "https://stellar.expert/explorer/testnet/tx/fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a",
    detail: "Digest 0xf83ec7...76cc8 reserved and burned via CCTP domain 27 -> 0",
  },
  {
    id: "L03-EXECUTE",
    label: "Outbound Vault receiveCctp + execute COMPLETED",
    chain: "eip155:11155111",
    txHash: "0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1",
    explorerUrl: "https://sepolia.etherscan.io/tx/0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1",
    detail: "OrbitraVault funded ReferenceDeposit (after receiveCctp 0x700cce...eb65e; withdrawn via 0x32b568...fe7f)",
  },
  {
    id: "L04-REJECT",
    label: "Over-cap ReferenceDeposit RECOVERABLE",
    chain: "eip155:11155111",
    txHash: "0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832",
    explorerUrl: "https://sepolia.etherscan.io/tx/0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832",
    detail: "2.0000000 USDC dispatch dc6432...1d7 exceeded deployed ReferenceDeposit cap; vault transitioned claim to RECOVERABLE",
  },
  {
    id: "L04-RECLAIM",
    label: "Beneficiary reclaim 100% net funds",
    chain: "eip155:11155111",
    txHash: "0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc",
    explorerUrl: "https://sepolia.etherscan.io/tx/0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc",
    detail: "Beneficiary recovered claim while source CCTP burn stayed final",
  },
  {
    id: "L06-DISPATCH",
    label: "LayerZero OFT V2 dispatch (0.1000000 ORBLZ)",
    chain: "stellar:testnet",
    txHash: "8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28",
    explorerUrl: "https://testnet.layerzeroscan.com/tx/8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28",
    detail: "Escrowed 1000000 ORBLZ on Stellar, paid 1822946 XLM stroops, emitted GUID 0xff83dad1...7cf1 (EID 40600 -> 40161)",
  },
  {
    id: "L06-DELIVERED",
    label: "LayerZero Executor Sepolia lzReceive DELIVERED",
    chain: "eip155:11155111",
    txHash: "0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8",
    explorerUrl: "https://sepolia.etherscan.io/tx/0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8",
    detail: "Autonomous Executor delivery minted 100000 atomic ORBLZ on OrbitraTestOFT (0x48b4f4...8342)",
  },
  {
    id: "L07-DISPATCH",
    label: "Axelar ITS burn & SendToHub dispatch (1.000000 ORBAX)",
    chain: "stellar:testnet",
    txHash: "a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8",
    explorerUrl: "https://testnet.axelarscan.io/gmp/a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8",
    detail: "Burned 1000000 ORBAX via CC7LAC4S... and paid 3000000 XLM stroops toward Axelar Hub",
  },
  {
    id: "L07-DELIVERED",
    label: "Axelar ITS 2-hop Sepolia mint executed",
    chain: "eip155:11155111",
    txHash: "0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3",
    explorerUrl: "https://sepolia.etherscan.io/tx/0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3",
    detail: "Following Axelar Hub child 0xb0f2afaf...-341372336 minted 1000000 atomic ORBAX on Sepolia",
  },
  {
    id: "ADV-REPLAY",
    label: "Adversarial CCTP & OFT spoof rejection (L1 FAILED)",
    chain: "eip155:11155111",
    txHash: "0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4",
    explorerUrl: "https://sepolia.etherscan.io/tx/0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4",
    detail: "Duplicate receiveCctp (0x65dab2...5f4) and non-endpoint OrbitraTestOFT.lzReceive (0xe587f5...9299) reverted on Sepolia",
  },
];

export function getCanonicalRoutes(mode: Mode = getOrbitraMode()): CanonicalRouteEntry[] {
  if (mode !== "TESTNET") {
    return [...CANONICAL_ROUTES];
  }
  return CANONICAL_ROUTES.map((entry) => {
    if (
      entry.capability.route === "cctp-stellar-sepolia-usdc-v1" ||
      entry.capability.route === "cctp-sepolia-stellar-usdc-v1"
    ) {
      return {
        ...entry,
        capability: {
          ...entry.capability,
          evidence: "LIVE_VERIFIED",
          available: true,
          reason: "Live verified on Stellar Testnet & Ethereum Sepolia (L02-L04, L08).",
        },
        blocker: "Cleared (CCTP V2 live on Stellar Testnet <-> Sepolia)",
      };
    }
    if (entry.capability.route === "oft-stellar-sepolia-orblz-v1") {
      return {
        ...entry,
        capability: {
          ...entry.capability,
          evidence: "LIVE_VERIFIED",
          available: true,
          reason: "Live verified on Stellar Testnet & Ethereum Sepolia (L06 DELIVERED 0.1000000 ORBLZ via CAERXR7A... -> 0x48b4f4...8342).",
        },
        blocker: "Cleared (LayerZero OFT V2 live on Stellar Testnet -> Sepolia)",
      };
    }
    return {
      ...entry,
      capability: {
        ...entry.capability,
        evidence: "LIVE_VERIFIED",
        available: true,
        reason: "Live verified on Stellar Testnet & Ethereum Sepolia (L07 2-hop ITS Hub -> 0xd1b631...1d8a).",
      },
      blocker: "Cleared (Axelar ITS live on Stellar Testnet -> Sepolia)",
    };
  });
}

export interface FixtureScenario {
  id: string;
  label: string;
  intentId: string;
  route: string;
  status: string;
  sourceGross: string;
  actualFee: string;
  actualCredit: string;
  claimRemaining: string;
  units: string;
  milestones: readonly string[];
  summary: string;
}

export const FIXTURE_SCENARIOS: readonly FixtureScenario[] = [
  {
    id: "success",
    label: "Local fixture · Completed reference deposit",
    intentId: "00000000-0000-4000-8000-000000000001",
    route: "cctp-stellar-sepolia-usdc-v1",
    status: "COMPLETED",
    sourceGross: "10000000",
    actualFee: "5000",
    actualCredit: "995000",
    claimRemaining: "0",
    units: "source 7, destination and fee 6",
    milestones: [
      "DRAFT",
      "AWAITING_APPROVAL",
      "AUTHORIZED",
      "RESERVED",
      "FINALIZED",
      "PENDING",
      "RECEIVED",
      "ACTION_PENDING",
      "COMPLETED",
    ],
    summary: "1.0000000 USDC dispatched on Stellar, 0.005000 fee, 0.995000 USDC deposited in ReferenceDeposit.",
  },
  {
    id: "recoverable",
    label: "Local fixture · Deposit failed, claim preserved",
    intentId: "00000000-0000-4000-8000-000000000004",
    route: "cctp-stellar-sepolia-usdc-v1",
    status: "RECOVERABLE",
    sourceGross: "20000000",
    actualFee: "10000",
    actualCredit: "1990000",
    claimRemaining: "1990000",
    units: "source 7, destination and fee 6",
    milestones: [
      "DRAFT",
      "AWAITING_APPROVAL",
      "AUTHORIZED",
      "RESERVED",
      "FINALIZED",
      "RECEIVED",
      "ACTION_PENDING",
      "ACTION_FAILED",
      "RECOVERABLE",
    ],
    summary: "2.0000000 USDC exceeded the 1.500000 ReferenceDeposit capacity. 1.990000 USDC remains recoverable in OrbitraVault.",
  },
  {
    id: "reclaimed",
    label: "Local fixture · Beneficiary reclaim",
    intentId: "00000000-0000-4000-8000-000000000005",
    route: "cctp-stellar-sepolia-usdc-v1",
    status: "RECLAIMED",
    sourceGross: "20000000",
    actualFee: "10000",
    actualCredit: "1990000",
    claimRemaining: "0",
    units: "source 7, destination and fee 6",
    milestones: [
      "DRAFT",
      "AWAITING_APPROVAL",
      "AUTHORIZED",
      "RESERVED",
      "FINALIZED",
      "RECEIVED",
      "ACTION_FAILED",
      "RECOVERABLE",
      "RECLAIMED",
    ],
    summary: "Beneficiary reclaimed the full 1.990000 USDC claim slot on Sepolia; original bridge transfer stays final.",
  },
  {
    id: "denial",
    label: "Local fixture · Policy denied before debit",
    intentId: "00000000-0000-4000-8000-000000000002",
    route: "cctp-stellar-sepolia-usdc-v1",
    status: "DENIED",
    sourceGross: "40000000",
    actualFee: "0",
    actualCredit: "0",
    claimRemaining: "0",
    units: "source 7, destination and fee 6",
    milestones: ["DRAFT", "DENIED"],
    summary: "4.0000000 USDC exceeded the 3.0000000 per-intent cap. Rejected prior to hold or debit.",
  },
];

export interface DocSpec {
  id: string;
  slug: readonly string[];
  href: string;
  sourceFile: string;
  section: string;
  title: string;
  description: string;
  authority: string;
  fallbackMarkdown: string;
}

export const DOC_ENTRIES: readonly DocSpec[] = [
  {
    id: "index",
    slug: [],
    href: "/docs",
    sourceFile: "docs/index.md",
    section: "Overview",
    title: "Orbitra documentation",
    description: "Learn how authorization, delivery and recovery work on testnet.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Orbitra documentation

Orbitra is the policy-controlled, recoverable settlement layer for cross-chain treasury operations.

## Prerequisites

- Run \`ORBITRA_MODE=LOCAL\` with pinned \`config/local.json\` and deterministic fixtures under \`spec/fixtures/\`.
- Live proof records (\`L01\`-\`L08\`) bind Stellar Testnet and Ethereum Sepolia deployments in \`config/testnet.manifest.json\` when \`ORBITRA_MODE=TESTNET\` (disabled when \`ORBITRA_MODE=LOCAL\`).

## Worked example

1. Define an immutable spending policy on Stellar (\`perIntent\`, \`daily\`, \`exposure\`, \`feeCap\`, \`minimum\`).
2. Approve an intent digest (\`ORBITRA/INTENT/1\`) and execute source dispatch.
3. Verify destination delivery and execute \`ReferenceDeposit.deposit\` on Sepolia, or reclaim eligible funds from \`OrbitraVault\`.

## Expected result

All postings balance in native atomic units without cross-asset valuation or hidden fees.

## Failure path

If a destination deposit fails capacity checks, \`OrbitraVault\` retains 100% of the net claim in \`RECOVERABLE\` for beneficiary retry or reclaim.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "getting-started/overview",
    slug: ["getting-started", "overview"],
    href: "/docs/getting-started/overview",
    sourceFile: "docs/getting-started/overview.md",
    section: "Getting started",
    title: "Architecture overview",
    description: "How Orbitra separates policy enforcement, cross-chain delivery, vault escrow, and reconciliation.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Architecture overview

Orbitra separates source policy control, provider delivery, destination claim custody, and durable PostgreSQL reconciliation.

## Prerequisites

- Separate test treasuries per active demonstration asset.
- Distinct wallet identities for administrators, operators, auditors, and bounded agent proposers.

## Worked example

A treasury intent binds an exact SHA-256 digest over \`epoch\`, \`org\`, \`treasury\`, \`policyHash\`, \`route\`, \`gross\`, \`beneficiary\`, \`action\`, \`minimum\`, \`feeCap\`, \`nativeCap\`, \`quoteHash\`, \`nonce\`, and \`deadline\`.

## Expected result

Source debits happen only after threshold admin approval and active limit checks on Soroban. Destination receipt creates a segregated claim in \`OrbitraVault\`.

## Failure path

If an API or database projection diverges from finalized chain events, state moves to \`RECONCILIATION_REQUIRED\` and halts new spends on that account.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "getting-started/quickstart",
    slug: ["getting-started", "quickstart"],
    href: "/docs/getting-started/quickstart",
    sourceFile: "docs/getting-started/quickstart.md",
    section: "Getting started",
    title: "Quickstart",
    description: "Verify the local workspace, inspect route manifests, and run the SDK foundation checks.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Quickstart

Run Orbitra in \`ORBITRA_MODE=LOCAL\` using frozen schemas and deterministic fixtures.

## Prerequisites

- Node \`22.22.0\`, \`pnpm@10.32.1\`, Rust \`1.100.1\`, and PostgreSQL \`17.12\` for full backend checks.
- Confirm \`config/local.json\` sets \`mode: "LOCAL"\` and \`routesEnabled: []\`.

## Worked example

\`\`\`bash
pnpm install
pnpm --filter @orbitra/web dev   # http://localhost:3000
pnpm --filter @orbitra/web typecheck
pnpm --filter @orbitra/web build
pnpm --filter @orbitra/web test
bash scripts/verify-worker.sh E08
\`\`\`

\`\`\`ts
import { Orbitra } from "@orbitra/sdk";

const sdk = new Orbitra();
// Foundation stub throws OrbitraUnavailableError (DEPENDENCY_UNAVAILABLE) in LOCAL mode.
\`\`\`

## Expected result

Typecheck and unit tests pass with zero unverified live route claims.

## Failure path

Calling \`sdk.capabilities()\` in the local foundation returns \`OrbitraUnavailableError\` (\`DEPENDENCY_UNAVAILABLE\`) until backend endpoints are enabled.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "getting-started/testnet-setup",
    slug: ["getting-started", "testnet-setup"],
    href: "/docs/getting-started/testnet-setup",
    sourceFile: "docs/getting-started/testnet-setup.md",
    section: "Getting started",
    title: "Testnet setup",
    description: "Prerequisites for Stellar Testnet and Ethereum Sepolia once live gates open.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Testnet setup

Testnet deployment requires operator-approved accounts, pinned contract manifests, and non-fixture configuration.

## Prerequisites

- Stellar Testnet (\`stellar:testnet\`) with passphrase \`Test SDF Network ; September 2015\`.
- Ethereum Sepolia (\`eip155:11155111\`) with dual verified RPC URLs.
- Valueless test assets only: testnet USDC, \`ORBLZ\`, \`ORBAX\`, test XLM, and Sepolia ETH.

## Worked example

1. Validate manifest schema against \`config/testnet.schema.json\`.
2. Verify \`epoch\`, \`specDigest\`, and \`ORBITRA_MODE=TESTNET\`.
3. Confirm single-key Stellar G accounts (Freighter/Varial) and EIP-1193 Sepolia EOAs.

## Expected result

Startup fails closed if any required RPC, epoch, or checksum mismatches the reviewed manifest.

## Failure path

A Stellar testnet reset invalidates the current deployment \`epoch\` and requires fresh contract deployment and manifest signing; no automatic replay occurs.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "concepts/treasury",
    slug: ["concepts", "treasury"],
    href: "/docs/concepts/treasury",
    sourceFile: "docs/concepts/treasury.md",
    section: "Core concepts",
    title: "Treasury model",
    description: "Dedicated Soroban policy contracts, role isolation, and per-asset accounting.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Treasury model

Each organization deploys a dedicated Soroban treasury policy contract (\`treasury-policy.wasm\`) per demonstration asset.

## Prerequisites

- Disjoint, non-empty \`admins\` and \`operators\` sets at \`__constructor\`.
- Up to 8 signers per role and up to 4 registered routes.

## Worked example

- \`ADMIN\` activates immutable policy versions, pauses or resumes transfers, grants bounded proposal access, and approves intent digests.
- \`OPERATOR\` prepares transactions, funds native provider gas (\`XLM\`), and submits transaction hashes.
- \`AGENT\` submits read-only deficit proposals within a cap; agents never hold approval or treasury keys.

## Expected result

Balances remain segregated per asset and never combine currencies into synthetic dollar totals.

## Failure path

Duplicate signers across roles, empty admin lists, or arbitrary sweep calls are rejected atomically with error codes \`Auth\` (1) or \`State\` (13).

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "concepts/policies",
    slug: ["concepts", "policies"],
    href: "/docs/concepts/policies",
    sourceFile: "docs/concepts/policies.md",
    section: "Core concepts",
    title: "Spending policies",
    description: "Immutable policy versions, caps, approval thresholds, and UTC midnight resets.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Spending policies

Policies govern exact atomic amounts, destination allowlists, fee ceilings, and distinct admin approval thresholds.

## Prerequisites

- Policy \`Rules\` specify \`start\`, \`end\`, \`asset\`, sorted \`routes\`, \`beneficiaries\`, \`actions\`, \`perIntent\`, \`daily\`, \`exposure\`, \`feeCap\`, \`nativeCap\`, \`minimum\`, \`threshold\`, and \`approvers\`.

## Worked example

Given \`perIntent = 30000000\`, \`daily = 40000000\`, and \`exposure = 60000000\` (7-decimal Stellar USDC = 3, 4, and 6 USDC):
- Two concurrent reservations of \`20000000\` against a \`30000000\` daily cap allow the first (\`HELD\`) and reject the second.
- At \`00:00 UTC\`, daily counters reset while \`lifetimeDispatched\` and active holds remain enforced.

## Expected result

Activating a new policy version atomically supersedes the prior version while leaving in-flight claims intact.

## Failure path

Any attempt to alter route, action, signer, or beneficiary after approval fails digest verification (\`ORBITRA/INTENT/1\`) before debit without consuming the approval.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "concepts/agents-and-authorization",
    slug: ["concepts", "agents-and-authorization"],
    href: "/docs/concepts/agents-and-authorization",
    sourceFile: "docs/concepts/agents-and-authorization.md",
    section: "Core concepts",
    title: "Agents and authorization",
    description: "Bounded deterministic proposals without treasury key custody or auto-dispatch.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Agents and authorization

Delegated agents compute deterministic target deficits and create proposals for human review.

## Prerequisites

- Active on-chain \`Grant\` binding one \`agent\` address, one \`route\`, one \`asset\`, a per-proposal \`cap\`, and \`until\` timestamp.
- Finalized balance observations no older than 60 seconds.

## Worked example

\`Deficit = max(0, target - observedDestination - matchedInboundCommitted)\`.
If deficit is \`10000000\` atomic units and within \`cap\`, \`Planner::propose\` returns an \`AgentProposal\` with exact quote, fee currency, and human approval requirement.

## Expected result

A human operator converts the proposal into an intent, and distinct treasury admins approve the digest in their wallets.

## Failure path

If target is already met (\`deficit = 0\`), observation is stale, or the grant was revoked, creation fails closed with \`422 POLICY_DENIED\` or \`403 FORBIDDEN\`.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "concepts/intent-lifecycle",
    slug: ["concepts", "intent-lifecycle"],
    href: "/docs/concepts/intent-lifecycle",
    sourceFile: "docs/concepts/intent-lifecycle.md",
    section: "Core concepts",
    title: "Intent lifecycle",
    description: "Coupled state machines from DRAFT and RESERVED through FINALIZED, DELIVERED, COMPLETED, or RECLAIMED.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Intent lifecycle

Orbitra tracks 8 coupled sub-machines (\`proposal\`, \`reservation\`, \`source\`, \`delivery\`, \`receipt\`, \`action\`, \`recovery\`, \`policy\`) into a deterministic public status.

## Prerequisites

- Transitions apply only when prior state, actor authority, network, and causal predecessors match \`transitions.yaml\`.

## Worked example

Happy path (\`success.json\`):
\`DRAFT\` -> \`AWAITING_APPROVAL\` -> \`AUTHORIZED\` -> \`RESERVED\` -> \`FINALIZED\` -> \`PENDING\` -> \`RECEIVED\` -> \`ACTION_PENDING\` -> \`COMPLETED\`.

## Expected result

Each state transition emits one immutable audit record and balanced double-entry ledger postings keyed by \`postingKey\`.

## Failure path

If a wallet broadcast response drops, the intent enters \`SUBMISSION_UNKNOWN\`. Operators must inspect chain state using the original hash and never sign a replacement nonce while ambiguous.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "concepts/settlement-and-recovery",
    slug: ["concepts", "settlement-and-recovery"],
    href: "/docs/concepts/settlement-and-recovery",
    sourceFile: "docs/concepts/settlement-and-recovery.md",
    section: "Core concepts",
    title: "Settlement and recovery",
    description: "Segregated Sepolia vault custody, reference deposit verification, and conditional beneficiary reclaim.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Settlement and recovery

Outbound Circle CCTP transfers with action \`REFERENCE_DEPOSIT\` fund a segregated claim in \`OrbitraVault.sol\` on Sepolia.

## Prerequisites

- Exact 92-byte \`ORB1\` hook (\`"ORB1" + digest[32] + beneficiary[20] + referenceDeposit[20] + minimum[16]\`).
- Destination \`ReferenceDeposit\` enforces a maximum per-deposit capacity (e.g. \`1500000\` atomic USDC = \`1.500000 USDC\`).

## Worked example

1. Sending \`20000000\` Stellar USDC (\`1990000\` net after \`10000\` fee) fills the vault claim slot via \`receiveCctp\`.
2. Calling \`execute\` attempts \`ReferenceDeposit.deposit\`. Because \`1990000 > 1500000\`, \`ReferenceDeposit\` reverts with \`Orbitra(15)\` (\`Capacity\`).
3. \`OrbitraVault\` catches the error, resets allowance, keeps \`1990000\` in the slot, and marks the claim \`RECOVERABLE\`.
4. Only the named \`beneficiary\` can call \`reclaim(digest)\` to withdraw the exact \`1990000\` USDC once.

## Expected result

Beneficiary receives 100% of the funded net claim; the original cross-chain burn stays final and accounted for.

## Failure path

Retries cannot race reclaims; non-beneficiaries and duplicate claims revert atomically.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "concepts/money-fees-and-finality",
    slug: ["concepts", "money-fees-and-finality"],
    href: "/docs/concepts/money-fees-and-finality",
    sourceFile: "docs/concepts/money-fees-and-finality.md",
    section: "Core concepts",
    title: "Money, fees, and finality",
    description: "Canonical integer strings, precision scaling, native gas separation, and chain finality rules.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Money, fees, and finality

All API amounts use canonical base-10 integer strings matching \`^(0|[1-9][0-9]{0,37})$\`.

## Prerequisites

- Exact-in mode only. No floating point numbers, scientific notation, signs, or cross-asset price feeds.

## Worked example

- Stellar USDC has 7 decimals; Sepolia USDC and CCTP message units have 6 decimals.
- Outbound \`1234560\` Stellar units convert cleanly to \`123456\` message units.
- \`10000001\` (a 7th-digit dust remainder) is rejected preflight with \`422 INVALID_AMOUNT\`.
- Operator native gas (\`XLM\` / \`ETH\`) is tracked separately from claim principal.

## Expected result

Ledger postings balance per asset across \`opening\`, \`free\`, \`held\`, \`transit\`, \`bridge\`, \`fees\`, \`claim\`, \`deposit\`, \`beneficiary\`, and \`discrepancy\`.

## Failure path

If actual received units fall short of attested expectations, the receipt enters \`DISPUTED\` (\`RECONCILIATION_REQUIRED\`).

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "integrations/overview",
    slug: ["integrations", "overview"],
    href: "/docs/integrations/overview",
    sourceFile: "docs/integrations/overview.md",
    section: "Integrations",
    title: "Integrations overview",
    description: "Four directed testnet routes across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Integrations overview

Orbitra supports four explicitly pinned directed routes between \`stellar:testnet\` and \`eip155:11155111\`.

## Prerequisites

- Route activation requires matching deployment manifest checksums, verified peer contracts, and passing live proofs.
- Automatic provider fallback after source submission is forbidden.

## Worked example

| Route ID | Provider | Asset | Operation | Status |
|---|---|---|---|---|
| \`cctp-stellar-sepolia-usdc-v1\` | CCTP_V2 | Test USDC | \`TRANSFER_AND_ACTION\` | Documented / Unavailable |
| \`cctp-sepolia-stellar-usdc-v1\` | CCTP_V2 | Test USDC | \`TRANSFER\` | Documented / Unavailable |
| \`oft-stellar-sepolia-orblz-v1\` | LZ_OFT_V2 | ORBLZ | \`TRANSFER\` | Unverified / Unavailable |
| \`its-stellar-sepolia-orbax-v1\` | AXELAR_ITS | ORBAX | \`TRANSFER\` | Unverified / Unavailable |

## Expected result

Requests targeting disabled routes fail closed with \`422 UNSUPPORTED_ROUTE\`.

## Failure path

Mainnet routes, USDT0, exact-output quotes, and arbitrary GMP calls are unsupported in H.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "integrations/cctp",
    slug: ["integrations", "cctp"],
    href: "/docs/integrations/cctp",
    sourceFile: "docs/integrations/cctp.md",
    section: "Integrations",
    title: "Circle CCTP V2",
    description: "Stellar domain 27 to Sepolia domain 0 burn, attestation, vault mint, and inbound forwarding.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Circle CCTP V2

Circle CCTP V2 moves test USDC between Stellar Testnet (domain \`27\`) and Ethereum Sepolia (domain \`0\`) with Standard finality (\`>= 2000\`). Both directed USDC routes (\`cctp-stellar-sepolia-usdc-v1\` and \`cctp-sepolia-stellar-usdc-v1\`) are live-verified on Stellar Testnet and Ethereum Sepolia.

## Prerequisites

- Verified Stellar CCTP V2 contracts: Messenger \`CDNG7HXAPBWICI2E3AUBP3YZWZELJLYSB6F5CC7WLDTLTHVM74SLRTHP\`, Transmitter \`CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY\`, Forwarder \`CA66Q2WFBND6V4UEB7RD4SAXSVIWMD6RA4X3U32ELVFGXV5PJK4T4VSZ\`.
- Verified Sepolia CCTP V2 contracts: Messenger \`0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA\`, Transmitter \`0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275\`.
- Deployed Orbitra CCTP contracts: Soroban \`TreasuryPolicy\` \`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\`, Soroban \`RailCctp\` \`CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T\`, Sepolia \`OrbitraVault\` \`0x1324eE360C5e0B18fc793DE9712F3266447Da7BA\`, Sepolia \`ReferenceDeposit\` \`0x2A4951dec50691aCe423b828eDeA7bb190838F7d\`.
- Temporary single-ledger SAC allowance granted to the pinned messenger and verified back to zero after burn.

## Worked example

Outbound (\`cctp-stellar-sepolia-usdc-v1\`, \`TRANSFER_AND_ACTION\`, \`7 -> 6\`, min \`10\`, max \`20000000\`): \`TreasuryPolicy\` routes through \`RailCctp\` calling \`deposit_for_burn_with_hook\` with the 92-byte \`ORB1\` hook targeting \`OrbitraVault\` (\`0x1324eE360C5e0B18fc793DE9712F3266447Da7BA\`) and downstream \`ReferenceDeposit\` (\`0x2A4951dec50691aCe423b828eDeA7bb190838F7d\`).
Inbound (\`cctp-sepolia-stellar-usdc-v1\`, \`TRANSFER\`, \`6 -> 7\`, min \`1\`, max \`3000000\`): \`mint_and_forward\` delivers test USDC from Sepolia directly to the Stellar \`TreasuryPolicy\` C-address \`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\`.

## Expected result

\`OrbitraVault.receiveCctp\` verifies header/body versions, domain \`27 -> 0\`, \`amount - feeExecuted >= minimum\`, and token balance delta before creating a claim.

## Failure path

Preflight rejects wrong forwarder callers, stale fee quotes, or 7th-digit dust without burning USDC. On Sepolia, non-endpoint callers and replay attempts revert on L1 (\`L05\`, paired with simulation checks), and over-capacity \`ReferenceDeposit\` rejections preserve exact single-beneficiary reclaim (\`L04\`).

## Related evidence

Live testnet proofs \`L01\`-\`L05\` verify deployed contract readbacks, CCTP USDC attestation and credit, \`ReferenceDeposit\` execution, over-capacity reclaim, and negative L1 revert plus simulation checks. See \`docs/reference/release-evidence.md\` and \`config/testnet.manifest.json\`.`,
  },
  {
    id: "integrations/layerzero",
    slug: ["integrations", "layerzero"],
    href: "/docs/integrations/layerzero",
    sourceFile: "docs/integrations/layerzero.md",
    section: "Integrations",
    title: "LayerZero OFT V2",
    description: "Locked ORBLZ SAC on Stellar Testnet (EID 40600) to Sepolia OFT (EID 40161).",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# LayerZero OFT V2

LayerZero OFT V2 moves test \`ORBLZ\` from Stellar Testnet (EID \`40600\`) to Ethereum Sepolia (EID \`40161\`) on route \`oft-stellar-sepolia-orblz-v1\` (\`TRANSFER\`, \`7 -> 6\`, min \`10\`, max \`10000000\`, \`LIVE_VERIFIED\`).

## Prerequisites

- Verified LayerZero V2 endpoints: Stellar Testnet \`CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV\` and Ethereum Sepolia \`0x6edce65403992e310a62460808c4b910d972f10f\`.
- Shared Soroban \`TreasuryPolicy\` \`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\` upgraded and bound to \`RailLayerzero\` (\`pin_wasm\` \`3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f\`, \`upgrade\` \`f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2\`, \`set_rails\` \`e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2\`).
- Deployed Orbitra LayerZero contracts: Soroban \`RailLayerzero\` \`CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR\`, Stellar \`ORBLZ\` SAC \`CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO\`, and Sepolia \`OrbitraTestOFT\` \`0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342\`.
- Default destination execution gas configured to \`DEFAULT_LZ_RECEIVE_GAS=800_000\`.

## Worked example

In live proof \`L06\`, shared \`TreasuryPolicy\` \`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\` dispatches through \`RailLayerzero\` (\`CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR\`), sending \`1000000\` atomic (\`0.1000000 ORBLZ\` on 7-decimal SAC \`CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO\`) with \`DEFAULT_LZ_RECEIVE_GAS=800_000\`.

## Expected result

LayerZero V2 delivers the cross-chain message to Sepolia \`OrbitraTestOFT\` (\`0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342\`), scaling \`7 -> 6\` decimals and minting \`100000\` atomic (\`0.100000 ORBLZ\`) to the recipient.

## Failure path

Amounts with 7th-digit dust (not divisible by \`10\`), out-of-range amounts (\`< 10\` or \`> 10000000\`), or unsupported directions (\`422 UNSUPPORTED_ROUTE\`) are rejected before dispatch. Non-endpoint delivery calls (\`0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299\`) and replay attempts revert on L1, and insufficient receive gas or disabled route state fails closed.

## Related evidence

Live testnet proof \`L06\` verifies the \`0.1000000 ORBLZ\` (\`1000000\` atomic) -> \`100000\` Sepolia mint through shared \`TreasuryPolicy\` \`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\`. See \`docs/reference/release-evidence.md\`, \`docs/reference/contract-addresses.md\`, and \`config/testnet.manifest.json\`.`,
  },
  {
    id: "integrations/axelar",
    slug: ["integrations", "axelar"],
    href: "/docs/integrations/axelar",
    sourceFile: "docs/integrations/axelar.md",
    section: "Integrations",
    title: "Axelar ITS",
    description: "Native Interchain Token ORBAX transfer between stellar-2026-q1-2 and ethereum-sepolia.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Axelar ITS

Axelar Interchain Token Service (ITS) moves test \`ORBAX\` from \`stellar-2026-q1-2\` to \`ethereum-sepolia\` via the two-hop Axelar Hub path on route \`its-stellar-sepolia-orbax-v1\` (\`TRANSFER\`, \`6 -> 6\`, min \`1\`, max \`1000000\`, \`LIVE_VERIFIED\`).

## Prerequisites

- Verified Axelar Stellar Testnet contracts: ITS \`CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP\` and Gateway \`CB2JYOOZPHO43R57TC5PXV22QICKIDC5NKRF62BZG2J6JYFUIQPIAYY3\`.
- Shared Soroban \`TreasuryPolicy\` \`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\` upgraded and bound to \`RailAxelar\` (\`pin_wasm\` \`3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f\`, \`upgrade\` \`f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2\`, \`set_rails\` \`e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2\`).
- Deployed Orbitra Axelar contracts: Soroban \`RailAxelar\` \`CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE\`, Stellar \`ORBAX\` ITS token \`CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4\` (\`tokenId\` \`0x665fee1f4ee6f3ddfe9ac78dd75886d1e4b48b066698602295e10dfbfe5e144c\`), and Sepolia \`ORBAX\` \`InterchainToken\` \`0xd1b6312217c8ce503be60a067a3b70a663941d8a\`.

## Worked example

In live proof \`L07\`, shared \`TreasuryPolicy\` \`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\` dispatches through \`RailAxelar\` (\`CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE\`), burning \`1000000\` atomic (\`1.000000 ORBAX\`) on Stellar ITS (\`CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4\`) with \`6 -> 6\` decimal parity (\`SendToHub\` via Axelar Hub).

## Expected result

Axelar ITS approves and executes the interchain transfer on Ethereum Sepolia, minting \`1000000\` atomic (\`1.000000 ORBAX\`) on \`InterchainToken\` \`0xd1b6312217c8ce503be60a067a3b70a663941d8a\`.

## Failure path

Out-of-range amounts (\`< 1\` or \`> 1000000\`), unsupported directions (\`422 UNSUPPORTED_ROUTE\`), or disabled route state fail closed without burning \`ORBAX\`. Invalid gateway proofs or unauthorized callers revert on L1.

## Related evidence

Live testnet proof \`L07\` verifies Stellar \`ORBAX\` burn and Sepolia \`InterchainToken\` mint through shared \`TreasuryPolicy\` \`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\`. See \`docs/reference/release-evidence.md\`, \`docs/reference/contract-addresses.md\`, and \`config/testnet.manifest.json\`.`,
  },
  {
    id: "integrations/wallets",
    slug: ["integrations", "wallets"],
    href: "/docs/integrations/wallets",
    sourceFile: "docs/integrations/wallets.md",
    section: "Integrations",
    title: "Wallets and signing",
    description: "Single-key Stellar SEP-10 accounts and EIP-1193 Sepolia EOAs with explicit transaction review.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Wallets and signing

Orbitra uses single-key Stellar G accounts for primary authentication and EIP-1193 Sepolia EOAs for destination actions and assisted inbound funding.

## Prerequisites

- No seed import, multisig wallet abstraction, M-accounts, or server-side transaction signers.
- Challenge digests expire in 120 seconds and are consumed once via \`SEP-10\` or \`SIWE\` (chain \`11155111\`).

## Worked example

1. Request \`POST /api/v1/auth/challenge\` and sign off-chain challenge in wallet.
2. Verify \`Prepared\` network, contract, method, recipient, gross, minimum, fee ceiling, and deadline before confirming in wallet.
3. Submit resulting transaction hash via \`POST /api/v1/intents/{intentId}/submit\`.

## Expected result

Switching accounts or networks during preparation immediately discards unsigned state and relocks sensitive controls.

## Failure path

Declining a wallet signature preserves \`PREPARED\` until expiry or void without claiming submission failure or success prematurely.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "developers/api-reference",
    slug: ["developers", "api-reference"],
    href: "/docs/developers/api-reference",
    sourceFile: "docs/developers/api-reference.md",
    section: "Developers",
    title: "API reference",
    description: "OpenAPI 3.1.0 HTTP endpoints, role permissions, idempotency, and CSRF headers.",
    authority: "OpenAPI, SDK and errors",
    fallbackMarkdown: `# API reference

Orbitra exposes OpenAPI \`3.1.0\` JSON endpoints (\`API 1.0.0\`) over same-origin HTTPS (or loopback in local mode).

## Prerequisites

- Authenticated mutations require \`__Host-orbitra\` session cookie, \`Idempotency-Key\` UUID, and \`X-Orbitra-CSRF\` header.
- Maximum JSON body size is \`64 KiB\`.

## Worked example

- Public read endpoints: \`GET /healthz\`, \`GET /readyz\`, \`GET /api/v1/capabilities\`, \`GET /api/v1/networks\`, \`GET /api/v1/assets\`, \`GET /api/v1/routes\`.
- Auth endpoints: \`POST /api/v1/auth/challenge\`, \`POST /api/v1/auth/verify\`, \`POST /api/v1/auth/logout\`, \`GET /api/v1/me\`.
- Intent lifecycle: \`POST /api/v1/quotes\`, \`POST /api/v1/treasuries/{id}/intents\`, \`POST .../evaluate\`, \`POST .../approvals\`, \`POST .../prepare\`, \`POST .../submit\`, \`GET .../receipt\`, \`GET .../recovery\`.

## Expected result

Responses conform strictly to \`spec/openapi.yaml\` and \`packages/generated-types\`.

## Failure path

Reusing an \`Idempotency-Key\` with a changed body returns \`409 IDEMPOTENCY_MISMATCH\`. P-tier webhook endpoints are excluded in H.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "developers/sdk",
    slug: ["developers", "sdk"],
    href: "/docs/developers/sdk",
    sourceFile: "docs/developers/sdk.md",
    section: "Developers",
    title: "SDK guide",
    description: "TypeScript (@orbitra/sdk) and Rust (orbitra-sdk) client initialization and polling rules.",
    authority: "OpenAPI, SDK and errors",
    fallbackMarkdown: `# SDK guide

Use \`@orbitra/sdk\` in TypeScript and \`orbitra_sdk::Client\` in Rust with OpenAPI-generated types.

## Prerequisites

- Same-origin HTTPS base URL (except localhost) and \`timeoutMs: 10000\`.
- In the local foundation, \`Orbitra.capabilities()\` throws \`OrbitraUnavailableError\`.

## Worked example

\`\`\`ts
import { Orbitra, OrbitraUnavailableError } from "@orbitra/sdk";

const client = new Orbitra();
try {
  await client.capabilities();
} catch (err) {
  if (err instanceof OrbitraUnavailableError) {
    console.error(err.code); // "DEPENDENCY_UNAVAILABLE"
  }
}
\`\`\`

## Expected result

GET requests retry at most twice with jitter respecting \`Retry-After\`. Writes never auto-retry.

## Failure path

Timeline polling runs every 5s, backs off to 30s after two minutes, and stops at 30 minutes or hidden tab.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "developers/events-webhooks",
    slug: ["developers", "events-webhooks"],
    href: "/docs/developers/events-webhooks",
    sourceFile: "docs/developers/events-webhooks.md",
    section: "Developers",
    title: "Events and webhooks",
    description: "Immutable transition event schemas and P-tier webhook boundary.",
    authority: "OpenAPI, SDK and errors",
    fallbackMarkdown: `# Events and webhooks

Orbitra records state changes using canonical transition events validated by \`transition.schema.json\`.

## Prerequisites

- Transition records carry \`id\`, \`orgId\`, \`subjectId\`, \`machine\`, \`prior\`, \`next\`, \`actor\`, \`type\`, \`revision\`, \`evidenceId\`, \`attempt\`, \`effectiveAt\`, and \`observedAt\`.
- Outbound webhook subscriptions (\`POST /webhooks\`) are **Tier P only** and unavailable in the H prototype.

## Worked example

\`\`\`json
{
  "machine": "proposal",
  "prior": "NONE",
  "next": "DRAFT",
  "actor": "MEMBER",
  "type": "orbitra.proposal.draft.v1",
  "revision": 1
}
\`\`\`

## Expected result

Clients poll \`GET /api/v1/intents/{intentId}/timeline\` in H to inspect ordered evidence.

## Failure path

Requests to webhook management endpoints in H are absent or rejected without exposing external callbacks.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "developers/errors",
    slug: ["developers", "errors"],
    href: "/docs/developers/errors",
    sourceFile: "docs/developers/errors.md",
    section: "Developers",
    title: "Error codes",
    description: "Canonical HTTP error schema, contract error mappings, and nextStep guidance.",
    authority: "OpenAPI, SDK and errors",
    fallbackMarkdown: `# Error codes

All API failures return the canonical \`Error\` schema (\`code\`, \`message\`, \`nextStep\`, \`retryable\`, \`traceId\`) without leaking credentials or stack traces.

## Prerequisites

- Error text comes verbatim from \`spec/errors.yaml\`.

## Worked example

| HTTP | Code | Retryable | Next step |
|---|---|---|---|
| 400 | \`INVALID_REQUEST\` | false | Edit the request. |
| 401 | \`SESSION_REQUIRED\` | false | Connect your wallet again. |
| 403 | \`FORBIDDEN\` | false | Ask a treasury administrator. |
| 404 | \`NOT_FOUND\` | false | Check the treasury and identifier. |
| 409 | \`STALE_QUOTE\` | false | Request a new quote. |
| 409 | \`SUBMISSION_UNKNOWN\` | false | Inspect the original transaction. |
| 422 | \`POLICY_DENIED\` | false | Review policy limits. |
| 422 | \`UNSUPPORTED_ROUTE\` | false | Review supported routes. |
| 422 | \`INVALID_AMOUNT\` | false | Check atomic units. |
| 422 | \`INVALID_PROOF\` | false | Check network and signer. |
| 503 | \`DEPENDENCY_UNAVAILABLE\` | true | Check status before continuing. |

## Expected result

Contract errors \`1..16\` map deterministically into the same HTTP status codes.

## Failure path

When \`retryable\` is \`false\`, do not repeat the mutation automatically.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "developers/examples",
    slug: ["developers", "examples"],
    href: "/docs/developers/examples",
    sourceFile: "docs/developers/examples.md",
    section: "Developers",
    title: "Worked examples",
    description: "Deterministic accounting vectors and scenario fixtures for testing.",
    authority: "OpenAPI, SDK and errors",
    fallbackMarkdown: `# Worked examples

Deterministic scenario fixtures under \`spec/fixtures/\` exercise success, denial, pending delay, recoverable failure, reclaim, and unknown submission states.

## Prerequisites

- Starting treasury balance: \`10.0000000\` Stellar test USDC (\`100000000\` subunits).

## Worked example

- **Success**: Gross \`1.0000000\`, fee \`0.005000\`, deposited \`0.995000\`. Remaining \`9.0000000 + 0.995000 + 0.005000 = 10.0000000\`.
- **Failed action & reclaim**: Gross \`2.0000000\`, fee \`0.010000\`, claim \`1.990000\` rejected at capacity \`1.500000\`, then reclaimed to beneficiary.
- **Dust rejection**: \`2.0000001\` rejected preflight before any hold or signature.

## Expected result

All test fixtures use synthetic \`00000000-...\` UUIDs and \`0x000...001\` hashes and never represent live transactions.

## Failure path

Mixing \`ORBLZ\` or \`ORBAX\` balances into \`USDC\` totals fails reconciliation immediately.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "operators/local-development",
    slug: ["operators", "local-development"],
    href: "/docs/operators/local-development",
    sourceFile: "docs/operators/local-development.md",
    section: "Operators",
    title: "Local development",
    description: "Isolated worker slots, local verification scripts, and pinned toolchains.",
    authority: "operator-approved public runbook",
    fallbackMarkdown: `# Local development

Orbitra runs locally in \`ORBITRA_MODE=LOCAL\` with isolated slot ports and offline fixtures.

## Prerequisites

- Slot isolation via \`scripts/worker-env.sh\` (\`ORBITRA_SLOT\` 0-8).
- Never commit secrets or run live testnet transactions in \`LOCAL\` mode.

## Worked example

\`\`\`bash
pnpm install
pnpm --filter @orbitra/web dev   # http://localhost:3000
bash scripts/doctor.sh E08
bash scripts/verify-worker.sh E08
\`\`\`

## Expected result

All web typecheck and unit tests pass deterministically against local fixtures.

## Failure path

Setting \`ORBITRA_MODE=TESTNET\` with fixture manifests causes fail-closed startup rejection.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "operators/deployment",
    slug: ["operators", "deployment"],
    href: "/docs/operators/deployment",
    sourceFile: "docs/operators/deployment.md",
    section: "Operators",
    title: "Deployment runbook",
    description: "Manifest binding, environment validation, and web security headers.",
    authority: "operator-approved public runbook",
    fallbackMarkdown: `# Deployment runbook

Public deployment requires signed manifest checksums, separate secret mounts (\`0400\`), and dual independent RPC endpoints.

## Prerequisites

- Closed blockers \`B01\` through \`B07\`.
- Verified \`ORBITRA_EPOCH\`, \`ORBITRA_SPEC_DIGEST\`, and \`ORBITRA_ORIGIN\`.

## Worked example

1. Verify immutable artifact checksums with \`scripts/provenance.sh\`.
2. Deploy PostgreSQL 17 with forced RLS across all 34 tables.
3. Enforce strict CSP (\`default-src 'self'\`, \`object-src 'none'\`, \`frame-ancestors 'none'\`) and \`no-store\` on private API routes.

## Expected result

Server and browser modes match and release integrity check passes before any route is enabled.

## Failure path

Any manifest drift or unreviewed critical change blocks promotion (\`ORB-REQ-034\`).

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "operators/monitoring-and-recovery",
    slug: ["operators", "monitoring-and-recovery"],
    href: "/docs/operators/monitoring-and-recovery",
    sourceFile: "docs/operators/monitoring-and-recovery.md",
    section: "Operators",
    title: "Monitoring and recovery",
    description: "Indexer checkpoints, discrepancy holds, backup restoration, and operator remediation limits.",
    authority: "operator-approved public runbook",
    fallbackMarkdown: `# Monitoring and recovery

The indexer checkpoints closed ledgers and finalized blocks atomically and pauses affected accounts on any discrepancy.

## Prerequisites

- Separate archive history source for Stellar and dual finalized RPC reads for Sepolia.
- Tested encrypted backup restore procedure (\`infra/backend/restore.sh\`).

## Worked example

1. On indexer restart between observation and commit, reload last checkpoint and replay overlapping ledger range idempotently.
2. On provider delay (\`> 30 min\`), flag \`DELAYED\` and continue observing the original provider key.

## Expected result

Postings, transitions, and balances match identically after restart or backup restore.

## Failure path

Never issue a duplicate source burn for a delayed or unknown submission. Operator remediation applies strictly to the original message.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "security/trust-model",
    slug: ["security", "trust-model"],
    href: "/docs/security/trust-model",
    sourceFile: "docs/security/trust-model.md",
    section: "Security",
    title: "Trust model",
    description: "Trust boundaries across wallets, Soroban contracts, EVM vaults, providers, indexers, and operators.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Trust model

Orbitra treats browser requests, server API projections, and unfinalized RPC reads as untrusted until matched against finalized on-chain proofs.

## Prerequisites

- Wallet owners control isolated testnet keys.
- Backend API identity cannot move treasury funds.

## Worked example

- **Source authority**: Only Soroban \`treasury-policy\` consumes a nonce and releases funds on-chain.
- **Destination custody**: \`OrbitraVault.sol\` has no admin sweep, no proxy upgrade, and pays only \`ReferenceDeposit\` or the immutable \`beneficiary\`.
- **External providers**: Circle attesters, LayerZero DVNs/executor, and Axelar Amplifier/ITS Hub remain explicit external trust assumptions.

## Expected result

Database or web compromise cannot forge a contract debit or redirect a funded claim.

## Failure path

Conflicting finalized proofs halt new spends (\`RECONCILIATION_REQUIRED\`) and require manual investigation.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "security/limitations",
    slug: ["security", "limitations"],
    href: "/docs/security/limitations",
    sourceFile: "docs/security/limitations.md",
    section: "Security",
    title: "Limitations",
    description: "Prototype scope boundaries, unaudited status, and non-reversible transfer conditions.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Limitations

Orbitra is an unaudited hackathon prototype targeting public testnets with valueless test assets only.

## Prerequisites

- Review these boundaries before connecting any test wallet.

## Worked example

1. **No independent audit**: Contracts and services have not undergone third-party security auditing.
2. **Conditional recovery only**: Only outbound Circle CCTP transfers with \`REFERENCE_DEPOSIT\` create reclaimable claims inside \`OrbitraVault\`. Standard \`TRANSFER\` routes (inbound CCTP, OFT \`ORBLZ\`, ITS \`ORBAX\`) do not have destination vault reclaim.
3. **No generalized reversal**: A beneficiary reclaim cannot undo a completed bridge burn/mint.
4. **No mainnet or fiat support**: Mainnet binaries, arbitrary custody, and dollar-pegged guarantees are excluded.

## Expected result

Evaluators and users verify every transaction parameter in their wallet before signing.

## Failure path

Sending real funds or trusting unverified explorer URLs violates prototype terms.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
  {
    id: "reference/contract-addresses",
    slug: ["reference", "contract-addresses"],
    href: "/docs/reference/contract-addresses",
    sourceFile: "docs/reference/contract-addresses.md",
    section: "Reference",
    title: "Contract addresses",
    description: "Pinned upstream provider addresses and Orbitra deployment manifest status.",
    authority: "approved evidence manifest",
    fallbackMarkdown: `# Contract addresses

Upstream provider addresses are pinned from official registries, and Orbitra treasury, rail, token, and vault deployments are live on Stellar Testnet and Ethereum Sepolia.

## Prerequisites

- Verify contract IDs and code hashes against \`config/testnet.manifest.json\` prior to enabling any route.
- Confirm \`TreasuryPolicy\` governance transactions (\`pin_wasm\`, \`upgrade\`, \`set_rails\`) match the active Stellar Testnet deployment before dispatching across shared rails.

## Worked example

- **Circle CCTP V2 Stellar Testnet**: Messenger \`CDNG7HXAPBWICI2E3AUBP3YZWZELJLYSB6F5CC7WLDTLTHVM74SLRTHP\`, Transmitter \`CBJ6MTCKKZG73PMDZCJMSFRD7DQEMI4FKDH7CGDSV4W6FHCRBCQAVVJY\`, Forwarder \`CA66Q2WFBND6V4UEB7RD4SAXSVIWMD6RA4X3U32ELVFGXV5PJK4T4VSZ\`.
- **Circle CCTP V2 Sepolia**: Messenger \`0x8FE6B999Dc680CcFDD5Bf7EB0974218be2542DAA\`, Transmitter \`0xE737e5cEBEEBa77EFE34D4aa090756590b1CE275\`.
- **LayerZero V2 Stellar Testnet Endpoint**: \`CALTBA5S6GRJEHAXFP45LGGLKWWAF7HTZCPNUBUJF2HWWRRLQNV35AIV\` (Sepolia \`0x6edce65403992e310a62460808c4b910d972f10f\`).
- **Axelar ITS Stellar Testnet**: ITS \`CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP\`, Gateway \`CB2JYOOZPHO43R57TC5PXV22QICKIDC5NKRF62BZG2J6JYFUIQPIAYY3\`.
- **Orbitra Stellar Testnet (Soroban)**:
  - \`TreasuryPolicy\` (shared across CCTP, LayerZero \`L06\`, and Axelar \`L07\`): \`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\`
    - \`pin_wasm\`: \`3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f\`
    - \`upgrade\`: \`f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2\`
    - \`set_rails\`: \`e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2\`
  - \`RailCctp\`: \`CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T\`
  - \`RailLayerzero\`: \`CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR\` (\`ORBLZ\` SAC \`CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO\`)
  - \`RailAxelar\`: \`CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE\` (\`ORBAX\` ITS \`CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4\`, \`tokenId\` \`0x665fee1f4ee6f3ddfe9ac78dd75886d1e4b48b066698602295e10dfbfe5e144c\`)
- **Orbitra Ethereum Sepolia**:
  - \`OrbitraVault\`: \`0x1324eE360C5e0B18fc793DE9712F3266447Da7BA\`
  - \`ReferenceDeposit\`: \`0x2A4951dec50691aCe423b828eDeA7bb190838F7d\`
  - \`OrbitraTestOFT\`: \`0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342\`
  - \`ORBAX\` \`InterchainToken\`: \`0xd1b6312217c8ce503be60a067a3b70a663941d8a\`

## Expected result

Enabled routes bind strictly to the verified manifest addresses above; disabled routes refuse quotes and dispatches until deployment addresses are bound in the verified manifest.

## Failure path

A testnet reset invalidates prior contract IDs and disables affected routes until redeployed and re-verified.

## Related evidence

See \`docs/reference/release-evidence.md\` and \`config/testnet.manifest.json\` for \`TreasuryPolicy\` governance hashes and live verification records \`L01\`-\`L08\`.`,
  },
  {
    id: "reference/route-capabilities",
    slug: ["reference", "route-capabilities"],
    href: "/docs/reference/route-capabilities",
    sourceFile: "docs/reference/route-capabilities.md",
    section: "Reference",
    title: "Route capabilities",
    description: "Normative capabilities, decimals, limits, and verification states for all four routes.",
    authority: "approved evidence manifest",
    fallbackMarkdown: `# Route capabilities

All four directed routes in \`spec/route-matrix.yaml\` start disabled (\`available: false\`) in \`ORBITRA_MODE=LOCAL\` unless enabled via \`ORBITRA_LIVE_VERIFIED_ROUTES\`. In the verified Stellar Testnet and Ethereum Sepolia release configuration (\`ORBITRA_MODE=TESTNET\`), all four routes are live-verified (\`LIVE_VERIFIED\`).

## Prerequisites

- Check \`GET /api/v1/routes\` and verify both \`available === true\` and \`evidence === "LIVE_VERIFIED"\` before treating a route as operational.
- Ensure \`ORBITRA_LIVE_VERIFIED_ROUTES\` lists the verified route IDs and the runtime binds the deployed addresses in \`config/testnet.manifest.json\`.

## Worked example

- \`cctp-stellar-sepolia-usdc-v1\`: \`TRANSFER_AND_ACTION\`, \`7 -> 6\`, min \`10\`, max \`20000000\`, \`LIVE_VERIFIED\` (\`TreasuryPolicy\` \`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\` + \`RailCctp\` \`CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T\` -> Sepolia \`OrbitraVault\` \`0x1324eE360C5e0B18fc793DE9712F3266447Da7BA\` and \`ReferenceDeposit\` \`0x2A4951dec50691aCe423b828eDeA7bb190838F7d\`).
- \`cctp-sepolia-stellar-usdc-v1\`: \`TRANSFER\`, \`6 -> 7\`, min \`1\`, max \`3000000\`, \`LIVE_VERIFIED\` (Sepolia CCTP V2 -> Stellar Testnet \`TreasuryPolicy\` \`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\`).
- \`oft-stellar-sepolia-orblz-v1\`: \`TRANSFER\`, \`7 -> 6\`, min \`10\`, max \`10000000\`, \`LIVE_VERIFIED\` (shared \`TreasuryPolicy\` \`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\` + \`RailLayerzero\` \`CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR\` + \`ORBLZ\` SAC \`CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO\` -> Sepolia \`OrbitraTestOFT\` \`0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342\`; live proof \`L06\` sent \`1000000\` atomic = \`0.1000000 ORBLZ\` and minted \`100000\` atomic on Sepolia with \`DEFAULT_LZ_RECEIVE_GAS=800_000\`).
- \`its-stellar-sepolia-orbax-v1\`: \`TRANSFER\`, \`6 -> 6\`, min \`1\`, max \`1000000\`, \`LIVE_VERIFIED\` (shared \`TreasuryPolicy\` \`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\` + \`RailAxelar\` \`CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE\` + \`ORBAX\` ITS \`CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4\` (\`tokenId\` \`0x665fee1f4ee6f3ddfe9ac78dd75886d1e4b48b066698602295e10dfbfe5e144c\`) -> Sepolia \`ORBAX\` \`InterchainToken\` \`0xd1b6312217c8ce503be60a067a3b70a663941d8a\`).

## Expected result

Clients surface exact capability badges (\`Documented\`, \`Unverified\`, \`Live testnet proof\`, \`Unsupported\`) without overclaiming readiness. Routes omitted from \`ORBITRA_LIVE_VERIFIED_ROUTES\` remain disabled.

## Failure path

Attempting to route an unsupported asset or direction returns \`422 UNSUPPORTED_ROUTE\`. Disabled routes fail closed on quote and dispatch.

## Related evidence

See \`docs/reference/contract-addresses.md\`, \`docs/reference/release-evidence.md\`, and \`config/testnet.manifest.json\` for deployed Stellar Testnet and Ethereum Sepolia contract addresses and \`L01\`-\`L08\` verification records.`,
  },
  {
    id: "reference/release-evidence",
    slug: ["reference", "release-evidence"],
    href: "/docs/reference/release-evidence",
    sourceFile: "docs/reference/release-evidence.md",
    section: "Reference",
    title: "Release evidence",
    description: "Status of live cases L01-L08 and release gate verification records.",
    authority: "approved evidence manifest",
    fallbackMarkdown: `# Release evidence

Stellar Testnet and Ethereum Sepolia deployments and \`L01\`-\`L08\` verification records are published across all four Orbitra routes.

## Prerequisites

- Live testnet verification covers \`L01\` through \`L08\` against deployed Stellar Testnet and Ethereum Sepolia contracts bound in \`config/testnet.manifest.json\`.
- Shared Soroban \`TreasuryPolicy\` \`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\` governance hashes:
  - \`pin_wasm\`: \`3bfa1d035fdb423c7beae3bd88b54ce5c903a102e8b2b8b06e74669624954a4f\`
  - \`upgrade\`: \`f3cd5955113328e746a07da17c4bc906c6a9e923f8dadde0877c7d7be1de67e2\`
  - \`set_rails\`: \`e78ed10bd70f8cc90e0e72dc93ddd599af7a0b661ce499c5620852e958f948b2\`

## Worked example

Verified live proof records:
- \`L01\`: Deployed policy (\`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\`) and vault (\`0x1324eE360C5e0B18fc793DE9712F3266447Da7BA\`) readbacks plus \`TreasuryPolicy\` \`pin_wasm\`, \`upgrade\`, and \`set_rails\` confirmation.
- \`L02\`: Sepolia funding (\`0x1996084883e8de8de8601ffd641bf717a3f4352e3af4a724fa92c2e66c66f11e\`) plus Stellar inbound \`mint_and_forward\` (\`3667e3b2f58163e30ca3c937d2a8786df0e90106fc9b37cb538148e4a5bd47fc\`) and outbound CCTP V2 USDC attestation via \`RailCctp\` (\`CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T\`).
- \`L03\`: Outbound dispatch (\`fb38c032bf905e73b6c07c433806005d894e46569c09c37061c1e489fdc81a2a\`) -> \`receiveCctp\` (\`0x700ccea5772b02daccd39d231506f4d88503f5b213f416227e6dd835e52eb65e\`) -> \`ReferenceDeposit\` (\`0x2A4951dec50691aCe423b828eDeA7bb190838F7d\`) \`execute\` (\`0x91659b13ef31a2f693f32fb4ed9d7b880f568d9153260fc72cfe296d277e8cf1\`) with zero remaining claim.
- \`L04\`: Over-capacity \`2.0000000 USDC\` dispatch (\`dc643296105aa60e0fb1129ad0de583f4b6269321b0344a2a5ec30bbd48391d7\`) -> \`RECOVERABLE\` (\`0x96386bc56ee9e84dbc1046c6683195a00969283c5418506cfc5c078328ae1832\`) and single exact beneficiary reclaim (\`0x11397ba564f79aec5540704e3ad9edb378152455f10b7467fe472f9215ff19fc\`).
- \`L05\`: Negative proof combining L1 \`FAILED\` duplicate replay (\`0x65dab2fb2aec2ee7f1d6f6d83bd96791e762eaaf7d37f144fac9f31e6fa085f4\`) and non-endpoint spoof (\`0xe587f5404712857e8eddd03a4d03b281d9a8bf7af861675a213f9de3d3959299\`) reverts plus Soroban simulation denial checks (\`4.0000000 USDC\` vs \`2.0000000\` cap, zero broadcast) with zero unauthorized debit.
- \`L06\`: LayerZero V2 transfer (\`8b1691b3bbb3aa99b8edd52b83e83873ff1fd6027f62d56c5d1d3de0f2193c28\`) via shared \`TreasuryPolicy\` (\`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\`) and \`RailLayerzero\` (\`CAERXR7A245GWVDNFLGTYMVEGTV3M7AEMCQUY75OISKXKOOLMNJBTAQR\`) sending \`1000000\` atomic (\`0.1000000 ORBLZ\` on SAC \`CBLUMDB4HSDCA7H72VA7ISSFSTWDNLZIJZQD4V4IKBFFTYXLNJXHHHKO\`) and minting \`100000\` atomic on Sepolia \`OrbitraTestOFT\` (\`0x48b4f43a1f98dcc12a81dda7b2883f5d4dba8342\`, tx \`0x44782e940f74876b29f610ade3b908cce39aac163831458ae0981f465e504ff8\`) with \`DEFAULT_LZ_RECEIVE_GAS=800_000\`.
- \`L07\`: Axelar ITS transfer (\`a1210f8e1a73623d9de2b91c8e485608d813a58b30037216e6103b974b4f0ff8\`) via shared \`TreasuryPolicy\` (\`CBLCHDITM32KKPBKKKJ226VYNT5UW6X7IHNGYDVWF4FNED42TURGE4AZ\`) and \`RailAxelar\` (\`CBLEARTJEXACZGD4LF2P4ZOYM2KIU5A5TIVJ75SNYJLOJ42QZLTAVTDE\`) burning \`1000000\` atomic (\`1.000000 ORBAX\` on Stellar ITS \`CAI6IJKNKWFTPRIRSPVFN4XSF3UNBAJPBJ7EN4LKFYIS56HD5NBJQJY4\`) and minting \`1000000\` atomic on Sepolia \`ORBAX\` \`InterchainToken\` (\`0xd1b6312217c8ce503be60a067a3b70a663941d8a\`, tx \`0xbaced0daf83c0b7bc7ee26d6f2645a55c593619cc85d51699d83ed0a6b02bbe3\`).
- \`L08\`: Restart reconciliation and SDK cross-client receipt parity verified under \`evidence/lead/live/L08.json\`.

## Expected result

Each live case binds exact on-chain contract addresses, verification metadata, and manifest hashes in \`config/testnet.manifest.json\` and \`evidence/lead/live/L01.json\`-\`L08.json\` without exposing private secrets.

## Failure path

In \`ORBITRA_MODE=LOCAL\`, synthetic fixture scenarios on \`/demo\` remain isolated from live testnet proof records so no local fixture is mistaken for on-chain evidence.

## Related evidence

See \`config/testnet.manifest.json\`, \`docs/LIMITATIONS.md\`, and \`docs/reference/contract-addresses.md\` for canonical per-case transaction hashes and pinned deployment addresses.`,
  },
  {
    id: "faq",
    slug: ["faq"],
    href: "/docs/faq",
    sourceFile: "docs/faq.md",
    section: "Reference",
    title: "Frequently asked questions",
    description: "Answers on test assets, conditional recovery, agent boundaries, and prototype readiness.",
    authority: "reviewed planning specification",
    fallbackMarkdown: `# Frequently asked questions

Answers to common operational and security questions about Orbitra.

## Prerequisites

- Read [Limitations](/docs/security/limitations) before testing.

## Worked example

- **Can Orbitra reverse a bridge transfer?** No. Once a source burn executes, the bridge transfer is final. Only an eligible funded \`OrbitraVault\` claim from outbound CCTP \`REFERENCE_DEPOSIT\` can be retried or reclaimed by its beneficiary.
- **Can an AI agent spend treasury funds autonomously?** No. Delegated agents only propose bounded operations within active grants; human administrators must approve and operators must sign dispatch.
- **Why do routes show Unavailable?** In \`ORBITRA_MODE=LOCAL\`, no live testnet proof has been published yet.

## Expected result

All claims match observed verification evidence.

## Failure path

If status shows \`Unknown\`, refresh or inspect \`/status\` before initiating any signed operation.

## Related evidence

Live testnet proof records \`L01\`-\`L08\` across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS are published in [Release evidence](/docs/reference/release-evidence) and \`config/testnet.manifest.json\` (\`ORBITRA_MODE=TESTNET\`; omitted when \`ORBITRA_MODE=LOCAL\`).`,
  },
];

export const DOC_SECTIONS: readonly string[] = [
  "Overview",
  "Getting started",
  "Core concepts",
  "Integrations",
  "Developers",
  "Operators",
  "Security",
  "Reference",
];

export interface LoadedDoc {
  spec: DocSpec;
  markdown: string;
  loadedFromDisk: boolean;
  prev: DocSpec | null;
  next: DocSpec | null;
}

function findRepoRoot(): string {
  const cwd = process.cwd();
  const candidates = [
    cwd,
    path.resolve(cwd, ".."),
    path.resolve(cwd, "../.."),
    path.resolve(cwd, "../../.."),
  ];
  for (const candidate of candidates) {
    if (fs.existsSync(path.join(candidate, "spec", "SHA256SUMS"))) {
      return candidate;
    }
  }
  return cwd;
}

export function resolveDocSpec(slugParts?: string[]): DocSpec | null {
  const cleanParts = slugParts ?? [];
  for (const part of cleanParts) {
    if (!part || part === "." || part === ".." || part.includes("/") || part.includes("\\")) {
      return null;
    }
  }
  const target = cleanParts.join("/");
  return DOC_ENTRIES.find((entry) => entry.slug.join("/") === target) ?? null;
}

export function loadDocBySlug(
  slugParts?: string[],
  options?: { docsRootOverride?: string },
): LoadedDoc | null {
  const spec = resolveDocSpec(slugParts);
  if (!spec) {
    return null;
  }
  const idx = DOC_ENTRIES.indexOf(spec);
  const prev = idx > 0 ? DOC_ENTRIES[idx - 1] : null;
  const next = idx < DOC_ENTRIES.length - 1 ? DOC_ENTRIES[idx + 1] : null;

  const repoRoot = findRepoRoot();
  const docsRoot = options?.docsRootOverride
    ? path.resolve(options.docsRootOverride)
    : path.resolve(repoRoot, "docs");
  const relFromDocs = spec.sourceFile.startsWith("docs/")
    ? spec.sourceFile.slice("docs/".length)
    : spec.sourceFile;
  const targetPath = path.resolve(docsRoot, relFromDocs);
  let loadedFromDisk = false;
  let markdown = spec.fallbackMarkdown;

  if (
    (targetPath === docsRoot || targetPath.startsWith(docsRoot + path.sep)) &&
    fs.existsSync(targetPath)
  ) {
    try {
      const diskContent = fs.readFileSync(targetPath, "utf8").trim();
      if (diskContent.length > 0) {
        loadedFromDisk = true;
        // If disk file is the minimal 3-line foundation stub (lacking sections), include structured overview sections below it.
        if (spec.id === "index" && !diskContent.includes("\n## ")) {
          const fallbackBody = spec.fallbackMarkdown.replace(/^#\s+[^\n]+\n+/, "");
          markdown = `${diskContent}\n\n${fallbackBody}`;
        } else {
          markdown = diskContent;
        }
      }
    } catch {
      loadedFromDisk = false;
    }
  }

  return { spec, markdown, loadedFromDisk, prev, next };
}

export interface DocSearchResult {
  id: string;
  href: string;
  title: string;
  section: string;
  description: string;
  snippet: string;
  searchText?: string;
}

export function getDocsSearchIndex(): DocSearchResult[] {
  return DOC_ENTRIES.map((entry) => {
    const loaded = loadDocBySlug([...entry.slug]);
    const body = loaded ? loaded.markdown : entry.fallbackMarkdown;
    return {
      id: entry.id,
      href: entry.href,
      title: entry.title,
      section: entry.section,
      description: entry.description,
      snippet: entry.description,
      searchText: `${entry.title}\n${entry.section}\n${entry.description}\n${body}`.replace(/\s+/g, " ").trim(),
    };
  });
}

export function searchDocs(query: string): DocSearchResult[] {
  const normalized = query.trim().toLowerCase();
  if (!normalized) {
    return DOC_ENTRIES.map((entry) => ({
      id: entry.id,
      href: entry.href,
      title: entry.title,
      section: entry.section,
      description: entry.description,
      snippet: entry.description,
    }));
  }

  const results: DocSearchResult[] = [];
  for (const entry of DOC_ENTRIES) {
    const loaded = loadDocBySlug([...entry.slug]);
    const body = loaded ? loaded.markdown : entry.fallbackMarkdown;
    const haystack = `${entry.title}\n${entry.section}\n${entry.description}\n${body}`.toLowerCase();
    const matchIndex = haystack.indexOf(normalized);
    if (matchIndex === -1) {
      continue;
    }

    const bodyLower = body.toLowerCase();
    const bodyIndex = bodyLower.indexOf(normalized);
    let snippet = entry.description;
    if (bodyIndex !== -1) {
      const start = Math.max(0, bodyIndex - 48);
      const end = Math.min(body.length, bodyIndex + normalized.length + 96);
      const prefix = start > 0 ? "..." : "";
      const suffix = end < body.length ? "..." : "";
      snippet = `${prefix}${body.slice(start, end).replace(/\s+/g, " ").trim()}${suffix}`;
    }

    results.push({
      id: entry.id,
      href: entry.href,
      title: entry.title,
      section: entry.section,
      description: entry.description,
      snippet,
    });
  }
  return results;
}

export interface SanitizedLink {
  safe: boolean;
  href: string | null;
  reason?: string;
}

const ALLOWED_INTERNAL_PREFIXES = [
  "/",
  "#",
];

function decodeHtmlEntities(input: string): string {
  return input
    .replace(/&#x([0-9a-f]+);?/gi, (_, hex: string) => {
      const code = Number.parseInt(hex, 16);
      return Number.isFinite(code) ? String.fromCodePoint(code) : "";
    })
    .replace(/&#([0-9]+);?/g, (_, dec: string) => {
      const code = Number.parseInt(dec, 10);
      return Number.isFinite(code) ? String.fromCodePoint(code) : "";
    });
}

export function sanitizeDocHref(rawHref: string, currentDocSourceFile = "docs/index.md"): SanitizedLink {
  const trimmed = rawHref.trim();
  if (!trimmed) {
    return { safe: false, href: null, reason: "Empty link omitted" };
  }

  const strippedControl = decodeHtmlEntities(trimmed).replace(/[\u0000-\u0020\u007f]+/g, "");
  const lower = strippedControl.toLowerCase();

  if (
    lower.startsWith("javascript:") ||
    lower.startsWith("data:") ||
    lower.startsWith("vbscript:") ||
    lower.startsWith("blob:") ||
    lower.startsWith("file:") ||
    lower.startsWith("//")
  ) {
    return { safe: false, href: null, reason: "Unsafe link scheme blocked" };
  }

  if (lower.startsWith("http://") || lower.startsWith("https://")) {
    if (getOrbitraMode() === "TESTNET" && lower.startsWith("https://")) {
      try {
        const parsed = new URL(trimmed);
        return { safe: true, href: parsed.toString(), reason: "External HTTPS reference" };
      } catch {
        return { safe: false, href: null, reason: "Invalid external URL" };
      }
    }
    return {
      safe: false,
      href: null,
      reason: "External proof or reference link unavailable in local mode",
    };
  }

  if (ALLOWED_INTERNAL_PREFIXES.some((prefix) => trimmed.startsWith(prefix))) {
    if (trimmed.startsWith("/docs")) {
      const cleanPath = trimmed.split("#")[0].split("?")[0];
      const suffix = cleanPath === "/docs" ? "" : cleanPath.slice("/docs/".length);
      const slugParts = suffix ? suffix.split("/").filter(Boolean) : [];
      if (!resolveDocSpec(slugParts)) {
        return { safe: false, href: null, reason: "Unrecognized doc route omitted" };
      }
      return { safe: true, href: trimmed.split("?")[0] };
    }
    const allowedAppRoutes = new Set([
      "/",
      "/product",
      "/how-it-works",
      "/integrations",
      "/security",
      "/developers",
      "/demo",
      "/status",
      "/about",
      "/privacy",
      "/terms",
      "/app",
    ]);
    const routeOnly = trimmed.split("#")[0].split("?")[0];
    if (trimmed.startsWith("#") || allowedAppRoutes.has(routeOnly)) {
      return { safe: true, href: trimmed.split("?")[0] };
    }
    return { safe: false, href: null, reason: "Unlisted route omitted" };
  }

  // Relative markdown link resolution (e.g., "./quickstart.md" or "../concepts/policies.md")
  if (trimmed.includes(":")) {
    return { safe: false, href: null, reason: "Unsupported URI scheme blocked" };
  }

  const baseDir = path.posix.dirname(currentDocSourceFile);
  const [relPath, hashPart] = trimmed.split("#");
  const normalized = path.posix.normalize(path.posix.join(baseDir, relPath));
  if (!normalized.startsWith("docs/")) {
    return { safe: false, href: null, reason: "Path traversal blocked" };
  }
  const withoutExt = normalized.replace(/\.md$/i, "");
  const slugStr = withoutExt === "docs/index" ? "" : withoutExt.slice("docs/".length);
  const parts = slugStr ? slugStr.split("/").filter(Boolean) : [];
  const resolved = resolveDocSpec(parts);
  if (!resolved) {
    return { safe: false, href: null, reason: "Unmapped relative doc link omitted" };
  }
  return {
    safe: true,
    href: hashPart ? `${resolved.href}#${hashPart}` : resolved.href,
  };
}

export type InlineNode =
  | { type: "text"; value: string }
  | { type: "code"; value: string }
  | { type: "strong"; children: InlineNode[] }
  | { type: "link"; label: string; href: string }
  | { type: "blocked_link"; label: string; reason: string };

export type MarkdownBlock =
  | { type: "heading"; depth: 1 | 2 | 3 | 4; children: InlineNode[] }
  | { type: "paragraph"; children: InlineNode[] }
  | { type: "code"; language: string; value: string }
  | { type: "list"; ordered: boolean; items: InlineNode[][] }
  | { type: "blockquote"; children: InlineNode[] }
  | { type: "table"; headers: InlineNode[][]; rows: InlineNode[][][] }
  | { type: "hr" };

export function parseInlineMarkdown(input: string, sourceFile = "docs/index.md"): InlineNode[] {
  const nodes: InlineNode[] = [];
  let cursor = 0;

  while (cursor < input.length) {
    // Inline code `...`
    if (input[cursor] === "`") {
      const end = input.indexOf("`", cursor + 1);
      if (end !== -1) {
        nodes.push({ type: "code", value: input.slice(cursor + 1, end) });
        cursor = end + 1;
        continue;
      }
    }

    // Bold **...**
    if (input.startsWith("**", cursor)) {
      const end = input.indexOf("**", cursor + 2);
      if (end !== -1) {
        nodes.push({
          type: "strong",
          children: parseInlineMarkdown(input.slice(cursor + 2, end), sourceFile),
        });
        cursor = end + 2;
        continue;
      }
    }

    // Link [label](href)
    if (input[cursor] === "[") {
      const closeBracket = input.indexOf("]", cursor + 1);
      if (closeBracket !== -1 && input[closeBracket + 1] === "(") {
        const closeParen = input.indexOf(")", closeBracket + 2);
        if (closeParen !== -1) {
          const label = input.slice(cursor + 1, closeBracket);
          const rawHref = input.slice(closeBracket + 2, closeParen);
          const sanitized = sanitizeDocHref(rawHref, sourceFile);
          if (sanitized.safe && sanitized.href) {
            nodes.push({ type: "link", label, href: sanitized.href });
          } else {
            nodes.push({
              type: "blocked_link",
              label,
              reason: sanitized.reason ?? "Link unavailable",
            });
          }
          cursor = closeParen + 1;
          continue;
        }
      }
    }

    // Plain text up to next special token
    let next = cursor + 1;
    while (
      next < input.length &&
      input[next] !== "`" &&
      input[next] !== "[" &&
      !input.startsWith("**", next)
    ) {
      next += 1;
    }
    nodes.push({ type: "text", value: input.slice(cursor, next) });
    cursor = next;
  }

  return nodes;
}

function splitTableRow(line: string): string[] {
  const trimmed = line.trim().replace(/^\|/, "").replace(/\|$/, "");
  return trimmed.split("|").map((cell) => cell.trim());
}

function isTableSeparator(line: string): boolean {
  const cells = splitTableRow(line);
  return cells.length > 0 && cells.every((cell) => /^:?-{3,}:?$/.test(cell));
}

export function parseMarkdownToAst(markdown: string, sourceFile = "docs/index.md"): MarkdownBlock[] {
  const lines = markdown.replace(/\r\n/g, "\n").split("\n");
  const blocks: MarkdownBlock[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    const trimmed = line.trim();

    if (!trimmed) {
      i += 1;
      continue;
    }

    // Fenced code block
    if (trimmed.startsWith("```")) {
      const language = trimmed.slice(3).trim() || "text";
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i].trim().startsWith("```")) {
        codeLines.push(lines[i]);
        i += 1;
      }
      if (i < lines.length) {
        i += 1;
      }
      blocks.push({ type: "code", language, value: codeLines.join("\n") });
      continue;
    }

    // Horizontal rule
    if (/^---+$/.test(trimmed)) {
      blocks.push({ type: "hr" });
      i += 1;
      continue;
    }

    // Heading
    const headingMatch = /^(#{1,4})\s+(.+)$/.exec(trimmed);
    if (headingMatch) {
      const depth = headingMatch[1].length as 1 | 2 | 3 | 4;
      blocks.push({
        type: "heading",
        depth,
        children: parseInlineMarkdown(headingMatch[2], sourceFile),
      });
      i += 1;
      continue;
    }

    // Blockquote
    if (trimmed.startsWith("> ")) {
      const quoteLines: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith("> ")) {
        quoteLines.push(lines[i].trim().slice(2));
        i += 1;
      }
      blocks.push({
        type: "blockquote",
        children: parseInlineMarkdown(quoteLines.join(" "), sourceFile),
      });
      continue;
    }

    // Markdown table
    if (trimmed.includes("|") && i + 1 < lines.length && isTableSeparator(lines[i + 1])) {
      const headers = splitTableRow(line).map((cell) => parseInlineMarkdown(cell, sourceFile));
      i += 2;
      const rows: InlineNode[][][] = [];
      while (i < lines.length && lines[i].trim().includes("|") && lines[i].trim().length > 0) {
        rows.push(splitTableRow(lines[i]).map((cell) => parseInlineMarkdown(cell, sourceFile)));
        i += 1;
      }
      blocks.push({ type: "table", headers, rows });
      continue;
    }

    // Unordered list
    if (/^[-*]\s+/.test(trimmed)) {
      const items: InlineNode[][] = [];
      while (i < lines.length && /^[-*]\s+/.test(lines[i].trim())) {
        items.push(parseInlineMarkdown(lines[i].trim().replace(/^[-*]\s+/, ""), sourceFile));
        i += 1;
      }
      blocks.push({ type: "list", ordered: false, items });
      continue;
    }

    // Ordered list
    if (/^\d+\.\s+/.test(trimmed)) {
      const items: InlineNode[][] = [];
      while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
        items.push(parseInlineMarkdown(lines[i].trim().replace(/^\d+\.\s+/, ""), sourceFile));
        i += 1;
      }
      blocks.push({ type: "list", ordered: true, items });
      continue;
    }

    // Paragraph
    const paraLines: string[] = [];
    while (
      i < lines.length &&
      lines[i].trim() !== "" &&
      !lines[i].trim().startsWith("```") &&
      !/^#{1,4}\s+/.test(lines[i].trim()) &&
      !/^[-*]\s+/.test(lines[i].trim()) &&
      !/^\d+\.\s+/.test(lines[i].trim()) &&
      !lines[i].trim().startsWith("> ") &&
      !/^---+$/.test(lines[i].trim())
    ) {
      paraLines.push(lines[i].trim());
      i += 1;
    }
    blocks.push({
      type: "paragraph",
      children: parseInlineMarkdown(paraLines.join(" "), sourceFile),
    });
  }

  return blocks;
}

function renderInlineNodes(nodes: InlineNode[], keyPrefix: string): ReactNode[] {
  return nodes.map((node, index) => {
    const key = `${keyPrefix}-${index}`;
    switch (node.type) {
      case "text":
        return createElement(Fragment, { key }, node.value);
      case "code":
        return createElement("code", { key, className: "orb-mono" }, node.value);
      case "strong":
        return createElement("strong", { key }, renderInlineNodes(node.children, key));
      case "link":
        return createElement("a", { key, href: node.href }, node.label);
      case "blocked_link":
        return createElement(
          "span",
          { key, className: "orb-muted", title: node.reason },
          `${node.label} (${node.reason})`
        );
    }
  });
}

export interface DocsProps {
  doc: LoadedDoc;
  renderCodeBlock?: (code: string, language: string, key: string) => ReactNode;
}

export function Docs({ doc, renderCodeBlock }: DocsProps): ReactNode {
  const blocks = parseMarkdownToAst(doc.markdown, doc.spec.sourceFile);
  let skippedTopHeading = false;

  const renderedBlocks = blocks.map((block, index) => {
    const key = `block-${index}`;
    switch (block.type) {
      case "heading": {
        if (block.depth === 1 && !skippedTopHeading) {
          skippedTopHeading = true;
          return null;
        }
        const tag = block.depth === 1 ? "h2" : (`h${block.depth}` as "h2" | "h3" | "h4");
        return createElement(tag, { key }, renderInlineNodes(block.children, key));
      }
      case "paragraph":
        return createElement("p", { key }, renderInlineNodes(block.children, key));
      case "code":
        if (renderCodeBlock) {
          return renderCodeBlock(block.value, block.language, key);
        }
        return createElement(
          "div",
          { key, className: "orb-code-block" },
          createElement(
            "div",
            { className: "orb-code-header" },
            createElement("span", { className: "orb-mono" }, block.language)
          ),
          createElement(
            "pre",
            { className: "orb-code-pre" },
            createElement("code", null, block.value)
          )
        );
      case "list":
        return createElement(
          block.ordered ? "ol" : "ul",
          { key },
          block.items.map((item, idx) =>
            createElement("li", { key: `${key}-li-${idx}` }, renderInlineNodes(item, `${key}-li-${idx}`))
          )
        );
      case "blockquote":
        return createElement("blockquote", { key }, renderInlineNodes(block.children, key));
      case "hr":
        return createElement("hr", { key });
      case "table":
        return createElement(
          "div",
          {
            key,
            className: "orb-table-wrap",
            tabIndex: 0,
            role: "region",
            "aria-label": `${doc.spec.title} data table`,
          },
          createElement(
            "table",
            { className: "orb-table" },
            createElement(
              "thead",
              null,
              createElement(
                "tr",
                null,
                block.headers.map((head, hi) =>
                  createElement("th", { key: `${key}-h-${hi}`, scope: "col" }, renderInlineNodes(head, `${key}-h-${hi}`))
                )
              )
            ),
            createElement(
              "tbody",
              null,
              block.rows.map((row, ri) =>
                createElement(
                  "tr",
                  { key: `${key}-r-${ri}` },
                  row.map((cell, ci) =>
                    createElement("td", { key: `${key}-c-${ri}-${ci}` }, renderInlineNodes(cell, `${key}-c-${ri}-${ci}`))
                  )
                )
              )
            )
          )
        );
    }
  });

  return createElement("div", { className: "orb-markdown" }, renderedBlocks);
}
