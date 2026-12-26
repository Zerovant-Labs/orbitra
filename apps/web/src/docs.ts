import fs from "node:fs";
import path from "node:path";
import { createElement, isValidElement, type ReactNode } from "react";
import Markdown from "react-markdown";
import Link from "next/link.js";
import remarkGfm from "remark-gfm";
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
      ? "https://tallyrail.zerovant-labs.tech"
      : "http://localhost:3000");
  try {
    const parsed = new URL(raw);
    return parsed.origin;
  } catch {
    return getOrbitraMode() === "TESTNET"
      ? "https://tallyrail.zerovant-labs.tech"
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
      { label: "Quick preview", href: "/judge" },
      { label: "Receipt check", href: "/verify" },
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
      { label: "About Tallyrail", href: "/about" },
      { label: "Privacy", href: "/privacy" },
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
      reason: "Verified on testnet by CLI. This preview runs on sample data.",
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
      reason: "Verified on testnet by CLI. This preview runs on sample data.",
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
      reason: "Historical testnet record only. This preview runs on sample data.",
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
      reason: "Historical testnet record only. This preview runs on sample data.",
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
  {
    label: "RailCctp (2026-12-25)",
    chain: "stellar:testnet",
    address: "CBXZQJMBIZ5XTGURQMESQWF3GAU6J6AB4ESGMVWE45JK4CAEEXDLMYAS",
    explorerUrl: "https://stellar.expert/explorer/testnet/contract/CBXZQJMBIZ5XTGURQMESQWF3GAU6J6AB4ESGMVWE45JK4CAEEXDLMYAS",
    detail: "Current CCTP rail of the web app treasury CAK6JCTV...",
  },
  {
    label: "TreasuryPolicy, LayerZero (2026-12-25)",
    chain: "stellar:testnet",
    address: "CBUJO53ERDZSNGUIDA6NZ3TCGSEUNE6GMZBKLR3E25HG2DKWVX7MSYCC",
    explorerUrl: "https://stellar.expert/explorer/testnet/contract/CBUJO53ERDZSNGUIDA6NZ3TCGSEUNE6GMZBKLR3E25HG2DKWVX7MSYCC",
    detail: "Separate treasury that only sends over LayerZero. Tested with the Stellar CLI, not configured in the app.",
  },
  {
    label: "RailLayerzero (2026-12-25)",
    chain: "stellar:testnet",
    address: "CC5KYOMARTCLMO3D52LRDZNXOCXGNU6YAMSVSNNO2QOVCDGXBXWLVZDD",
    explorerUrl: "https://stellar.expert/explorer/testnet/contract/CC5KYOMARTCLMO3D52LRDZNXOCXGNU6YAMSVSNNO2QOVCDGXBXWLVZDD",
    detail: "LayerZero rail bound to that treasury. Tested with the Stellar CLI, not configured in the app.",
  },
  {
    label: "OrbitraTestOFT (2026-12-25)",
    chain: "eip155:11155111",
    address: "0x1607b2D4711bDf78B1A7566FE62d69B2d181Ad96",
    explorerUrl: "https://sepolia.etherscan.io/address/0x1607b2D4711bDf78B1A7566FE62d69B2d181Ad96",
    detail: "ORBLZ peer of that rail. Tested with the Stellar CLI, not configured in the app.",
  },
  {
    label: "TreasuryPolicy, Axelar (2026-12-25)",
    chain: "stellar:testnet",
    address: "CCWKONMYEMDF7N5TDNHWB6CBUMJRDF3HPG43POOMSBF2DKWA47TOMQOX",
    explorerUrl: "https://stellar.expert/explorer/testnet/contract/CCWKONMYEMDF7N5TDNHWB6CBUMJRDF3HPG43POOMSBF2DKWA47TOMQOX",
    detail: "Separate treasury that only sends over Axelar. Tested with the Stellar CLI, not configured in the app.",
  },
  {
    label: "RailAxelar (2026-12-25)",
    chain: "stellar:testnet",
    address: "CD66YZDOIBTGKN3ADUWWTQDH3H3MQ3VENUUJV2F77QEK66QI5T3GMM27",
    explorerUrl: "https://stellar.expert/explorer/testnet/contract/CD66YZDOIBTGKN3ADUWWTQDH3H3MQ3VENUUJV2F77QEK66QI5T3GMM27",
    detail: "Axelar rail bound to that treasury. Tested with the Stellar CLI, not configured in the app.",
  },
  {
    label: "ORBAX InterchainToken (2026-12-25)",
    chain: "eip155:11155111",
    address: "0x2f8019418101851d400B7dF352040E9d65F81D0b",
    explorerUrl: "https://sepolia.etherscan.io/address/0x2f8019418101851d400B7dF352040E9d65F81D0b",
    detail: "Remote token of ORBAX asset CBDEHONV... Tested with the Stellar CLI, not configured in the app.",
  },
  {
    label: "TreasuryPolicy, LayerZero (2026-12-26)",
    chain: "stellar:testnet",
    address: "CBZO4NGZJA5UCWCT54KL5MFQLGJR5PMGH3CVJA3UFOWBUG3OAV2MC7EB",
    explorerUrl: "https://stellar.expert/explorer/testnet/contract/CBZO4NGZJA5UCWCT54KL5MFQLGJR5PMGH3CVJA3UFOWBUG3OAV2MC7EB",
    detail: "LayerZero treasury created through the web app.",
  },
  {
    label: "RailLayerzero (2026-12-26)",
    chain: "stellar:testnet",
    address: "CAOU3L5KR4BTPABLNMVFGTH74XUTC6LCYXILITFIE3WPW5KBZ2PETA2K",
    explorerUrl: "https://stellar.expert/explorer/testnet/contract/CAOU3L5KR4BTPABLNMVFGTH74XUTC6LCYXILITFIE3WPW5KBZ2PETA2K",
    detail: "LayerZero rail bound to that treasury. Configured in the app.",
  },
  {
    label: "OrbitraTestOFT (2026-12-26)",
    chain: "eip155:11155111",
    address: "0x50B497Eb474bF1989DF9bd0f0EBA6208B8E2D350",
    explorerUrl: "https://sepolia.etherscan.io/address/0x50B497Eb474bF1989DF9bd0f0EBA6208B8E2D350",
    detail: "ORBLZ peer of that rail. Configured in the app.",
  },
  {
    label: "TreasuryPolicy, Axelar (2026-12-26)",
    chain: "stellar:testnet",
    address: "CBSPLLAOLEY2AEYMXYXT7NGZD5GE35HKCG6K5HAQ4QLSKFIZ3UQLE45E",
    explorerUrl: "https://stellar.expert/explorer/testnet/contract/CBSPLLAOLEY2AEYMXYXT7NGZD5GE35HKCG6K5HAQ4QLSKFIZ3UQLE45E",
    detail: "Axelar treasury created through the web app.",
  },
  {
    label: "RailAxelar (2026-12-26)",
    chain: "stellar:testnet",
    address: "CCFOTSI62SW5PJ47GFWJKV76BEMU766UYTATOFLO2OR4WMLQNEFQG5OX",
    explorerUrl: "https://stellar.expert/explorer/testnet/contract/CCFOTSI62SW5PJ47GFWJKV76BEMU766UYTATOFLO2OR4WMLQNEFQG5OX",
    detail: "Axelar rail bound to that treasury. Configured in the app.",
  },
  {
    label: "ORBAX InterchainToken (2026-12-26)",
    chain: "eip155:11155111",
    address: "0x11E2d9C7f2f50D03688D3BC0D10A524C7a694300",
    explorerUrl: "https://sepolia.etherscan.io/address/0x11E2d9C7f2f50D03688D3BC0D10A524C7a694300",
    detail: "Remote token of ORBAX asset CCQNIZ7C... Configured in the app.",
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
}

export const DOC_ENTRIES: readonly DocSpec[] = [
  {
    "id": "index",
    "slug": [],
    "href": "/docs",
    "sourceFile": "docs/index.md",
    "section": "Overview",
    "title": "Tallyrail documentation",
    "description": "Learn how authorization, delivery and recovery work on testnet.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "getting-started/overview",
    "slug": [
      "getting-started",
      "overview"
    ],
    "href": "/docs/getting-started/overview",
    "sourceFile": "docs/getting-started/overview.md",
    "section": "Getting started",
    "title": "Architecture overview",
    "description": "How Tallyrail separates policy enforcement, cross-chain delivery, vault escrow, and reconciliation.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "getting-started/quickstart",
    "slug": [
      "getting-started",
      "quickstart"
    ],
    "href": "/docs/getting-started/quickstart",
    "sourceFile": "docs/getting-started/quickstart.md",
    "section": "Getting started",
    "title": "Quickstart",
    "description": "Verify the local workspace, inspect route manifests, and run the SDK foundation checks.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "getting-started/testnet-setup",
    "slug": [
      "getting-started",
      "testnet-setup"
    ],
    "href": "/docs/getting-started/testnet-setup",
    "sourceFile": "docs/getting-started/testnet-setup.md",
    "section": "Getting started",
    "title": "Testnet setup",
    "description": "Prerequisites for Stellar Testnet and Ethereum Sepolia once live gates open.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "concepts/treasury",
    "slug": [
      "concepts",
      "treasury"
    ],
    "href": "/docs/concepts/treasury",
    "sourceFile": "docs/concepts/treasury.md",
    "section": "Core concepts",
    "title": "Treasury model",
    "description": "Dedicated Soroban policy contracts, role isolation, and per-asset accounting.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "concepts/policies",
    "slug": [
      "concepts",
      "policies"
    ],
    "href": "/docs/concepts/policies",
    "sourceFile": "docs/concepts/policies.md",
    "section": "Core concepts",
    "title": "Spending policies",
    "description": "Immutable policy versions, caps, approval thresholds, and UTC midnight resets.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "concepts/agents-and-authorization",
    "slug": [
      "concepts",
      "agents-and-authorization"
    ],
    "href": "/docs/concepts/agents-and-authorization",
    "sourceFile": "docs/concepts/agents-and-authorization.md",
    "section": "Core concepts",
    "title": "Agents and authorization",
    "description": "Bounded deterministic proposals without treasury key custody or auto-dispatch.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "concepts/intent-lifecycle",
    "slug": [
      "concepts",
      "intent-lifecycle"
    ],
    "href": "/docs/concepts/intent-lifecycle",
    "sourceFile": "docs/concepts/intent-lifecycle.md",
    "section": "Core concepts",
    "title": "Intent lifecycle",
    "description": "Coupled state machines from DRAFT and RESERVED through FINALIZED, DELIVERED, COMPLETED, or RECLAIMED.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "concepts/settlement-and-recovery",
    "slug": [
      "concepts",
      "settlement-and-recovery"
    ],
    "href": "/docs/concepts/settlement-and-recovery",
    "sourceFile": "docs/concepts/settlement-and-recovery.md",
    "section": "Core concepts",
    "title": "Settlement and recovery",
    "description": "Segregated Sepolia vault custody, reference deposit verification, and conditional beneficiary reclaim.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "concepts/money-fees-and-finality",
    "slug": [
      "concepts",
      "money-fees-and-finality"
    ],
    "href": "/docs/concepts/money-fees-and-finality",
    "sourceFile": "docs/concepts/money-fees-and-finality.md",
    "section": "Core concepts",
    "title": "Money, fees, and finality",
    "description": "Canonical integer strings, precision scaling, native gas separation, and chain finality rules.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "integrations/overview",
    "slug": [
      "integrations",
      "overview"
    ],
    "href": "/docs/integrations/overview",
    "sourceFile": "docs/integrations/overview.md",
    "section": "Integrations",
    "title": "Integrations overview",
    "description": "Four directed testnet routes across Circle CCTP V2, LayerZero OFT V2, and Axelar ITS.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "integrations/cctp",
    "slug": [
      "integrations",
      "cctp"
    ],
    "href": "/docs/integrations/cctp",
    "sourceFile": "docs/integrations/cctp.md",
    "section": "Integrations",
    "title": "Circle CCTP V2",
    "description": "Stellar domain 27 to Sepolia domain 0 burn, attestation, vault mint, and inbound forwarding.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "integrations/layerzero",
    "slug": [
      "integrations",
      "layerzero"
    ],
    "href": "/docs/integrations/layerzero",
    "sourceFile": "docs/integrations/layerzero.md",
    "section": "Integrations",
    "title": "LayerZero OFT V2",
    "description": "Locked ORBLZ SAC on Stellar Testnet (EID 40600) to Sepolia OFT (EID 40161).",
    "authority": "reviewed planning specification"
  },
  {
    "id": "integrations/axelar",
    "slug": [
      "integrations",
      "axelar"
    ],
    "href": "/docs/integrations/axelar",
    "sourceFile": "docs/integrations/axelar.md",
    "section": "Integrations",
    "title": "Axelar ITS",
    "description": "Native Interchain Token ORBAX transfer between stellar-2026-q1-2 and ethereum-sepolia.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "integrations/wallets",
    "slug": [
      "integrations",
      "wallets"
    ],
    "href": "/docs/integrations/wallets",
    "sourceFile": "docs/integrations/wallets.md",
    "section": "Integrations",
    "title": "Wallets and signing",
    "description": "Single-key Stellar SEP-10 accounts and EIP-1193 Sepolia EOAs with explicit transaction review.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "developers/api-reference",
    "slug": [
      "developers",
      "api-reference"
    ],
    "href": "/docs/developers/api-reference",
    "sourceFile": "docs/developers/api-reference.md",
    "section": "Developers",
    "title": "API reference",
    "description": "OpenAPI 3.1.0 HTTP endpoints, role permissions, idempotency, and CSRF headers.",
    "authority": "OpenAPI, SDK and errors"
  },
  {
    "id": "developers/sdk",
    "slug": [
      "developers",
      "sdk"
    ],
    "href": "/docs/developers/sdk",
    "sourceFile": "docs/developers/sdk.md",
    "section": "Developers",
    "title": "SDK guide",
    "description": "TypeScript (@orbitra/sdk) and Rust (orbitra-sdk) client initialization and polling rules.",
    "authority": "OpenAPI, SDK and errors"
  },
  {
    "id": "developers/events-webhooks",
    "slug": [
      "developers",
      "events-webhooks"
    ],
    "href": "/docs/developers/events-webhooks",
    "sourceFile": "docs/developers/events-webhooks.md",
    "section": "Developers",
    "title": "Events and webhooks",
    "description": "Immutable transition event schemas and P-tier webhook boundary.",
    "authority": "OpenAPI, SDK and errors"
  },
  {
    "id": "developers/errors",
    "slug": [
      "developers",
      "errors"
    ],
    "href": "/docs/developers/errors",
    "sourceFile": "docs/developers/errors.md",
    "section": "Developers",
    "title": "Error codes",
    "description": "Canonical HTTP error schema, contract error mappings, and nextStep guidance.",
    "authority": "OpenAPI, SDK and errors"
  },
  {
    "id": "developers/examples",
    "slug": [
      "developers",
      "examples"
    ],
    "href": "/docs/developers/examples",
    "sourceFile": "docs/developers/examples.md",
    "section": "Developers",
    "title": "Worked examples",
    "description": "Deterministic accounting vectors and scenario fixtures for testing.",
    "authority": "OpenAPI, SDK and errors"
  },
  {
    "id": "operators/local-development",
    "slug": [
      "operators",
      "local-development"
    ],
    "href": "/docs/operators/local-development",
    "sourceFile": "docs/operators/local-development.md",
    "section": "Operators",
    "title": "Local development",
    "description": "Isolated worker slots, local verification scripts, and pinned toolchains.",
    "authority": "operator-approved public runbook"
  },
  {
    "id": "operators/deployment",
    "slug": [
      "operators",
      "deployment"
    ],
    "href": "/docs/operators/deployment",
    "sourceFile": "docs/operators/deployment.md",
    "section": "Operators",
    "title": "Deployment runbook",
    "description": "Manifest binding, environment validation, and web security headers.",
    "authority": "operator-approved public runbook"
  },
  {
    "id": "operators/monitoring-and-recovery",
    "slug": [
      "operators",
      "monitoring-and-recovery"
    ],
    "href": "/docs/operators/monitoring-and-recovery",
    "sourceFile": "docs/operators/monitoring-and-recovery.md",
    "section": "Operators",
    "title": "Monitoring and recovery",
    "description": "Indexer checkpoints, discrepancy holds, backup restoration, and operator remediation limits.",
    "authority": "operator-approved public runbook"
  },
  {
    "id": "security/trust-model",
    "slug": [
      "security",
      "trust-model"
    ],
    "href": "/docs/security/trust-model",
    "sourceFile": "docs/security/trust-model.md",
    "section": "Security",
    "title": "Trust model",
    "description": "Trust boundaries across wallets, Soroban contracts, EVM vaults, providers, indexers, and operators.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "security/limitations",
    "slug": [
      "security",
      "limitations"
    ],
    "href": "/docs/security/limitations",
    "sourceFile": "docs/security/limitations.md",
    "section": "Security",
    "title": "Limitations",
    "description": "Scope boundaries, unaudited status, and non-reversible transfer conditions.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "reference/contract-addresses",
    "slug": [
      "reference",
      "contract-addresses"
    ],
    "href": "/docs/reference/contract-addresses",
    "sourceFile": "docs/reference/contract-addresses.md",
    "section": "Reference",
    "title": "Contract addresses",
    "description": "Pinned upstream provider addresses and Tallyrail deployment manifest status.",
    "authority": "approved evidence manifest"
  },
  {
    "id": "reference/route-capabilities",
    "slug": [
      "reference",
      "route-capabilities"
    ],
    "href": "/docs/reference/route-capabilities",
    "sourceFile": "docs/reference/route-capabilities.md",
    "section": "Reference",
    "title": "Route capabilities",
    "description": "Normative capabilities, decimals, limits, and verification states for all four routes.",
    "authority": "approved evidence manifest"
  },
  {
    "id": "reference/release-evidence",
    "slug": [
      "reference",
      "release-evidence"
    ],
    "href": "/docs/reference/release-evidence",
    "sourceFile": "docs/reference/release-evidence.md",
    "section": "Reference",
    "title": "Release evidence",
    "description": "Status of live cases L01-L08 and release gate verification records.",
    "authority": "approved evidence manifest"
  },
  {
    "id": "faq",
    "slug": [
      "faq"
    ],
    "href": "/docs/faq",
    "sourceFile": "docs/faq.md",
    "section": "Reference",
    "title": "Frequently asked questions",
    "description": "Answers on test assets, conditional recovery, agent boundaries, and readiness.",
    "authority": "reviewed planning specification"
  },
  {
    "id": "architecture/overview",
    "slug": ["architecture", "overview"],
    "href": "/docs/architecture/overview",
    "sourceFile": "docs/architecture/README.md",
    "section": "Architecture",
    "title": "Tallyrail architecture",
    "description": "System architecture index across topology, contracts, schema, sequences, trust boundaries, and decisions.",
    "authority": "repository architecture docs"
  },
  {
    "id": "architecture/system",
    "slug": ["architecture", "system"],
    "href": "/docs/architecture/system",
    "sourceFile": "docs/architecture/system.md",
    "section": "Architecture",
    "title": "System architecture",
    "description": "Runtime topology across web, API, indexer, PostgreSQL RLS, Stellar Testnet, and Sepolia.",
    "authority": "repository architecture docs"
  },
  {
    "id": "architecture/contract-interfaces",
    "slug": ["architecture", "contract-interfaces"],
    "href": "/docs/architecture/contract-interfaces",
    "sourceFile": "docs/architecture/contract-interfaces.md",
    "section": "Architecture",
    "title": "Contract interfaces",
    "description": "Public interfaces for TreasuryPolicy, rail contracts, and Sepolia settlement vaults.",
    "authority": "repository architecture docs"
  },
  {
    "id": "architecture/data-model",
    "slug": ["architecture", "data-model"],
    "href": "/docs/architecture/data-model",
    "sourceFile": "docs/architecture/data-model.md",
    "section": "Architecture",
    "title": "Data model",
    "description": "PostgreSQL 17 schema, forced RLS tables, projections, and R3 additive migrations.",
    "authority": "repository architecture docs"
  },
  {
    "id": "architecture/settlement-sequences",
    "slug": ["architecture", "settlement-sequences"],
    "href": "/docs/architecture/settlement-sequences",
    "sourceFile": "docs/architecture/settlement-sequences.md",
    "section": "Architecture",
    "title": "Settlement sequences",
    "description": "Sequence flows for CCTP V2, LayerZero OFT V2, Axelar ITS, and conditional recovery.",
    "authority": "repository architecture docs"
  },
  {
    "id": "architecture/trust-boundaries",
    "slug": ["architecture", "trust-boundaries"],
    "href": "/docs/architecture/trust-boundaries",
    "sourceFile": "docs/architecture/trust-boundaries.md",
    "section": "Architecture",
    "title": "Trust boundaries",
    "description": "Enforcement boundaries across wallets, API sessions, PostgreSQL RLS, contracts, and providers.",
    "authority": "repository architecture docs"
  },
  {
    "id": "architecture/decisions",
    "slug": ["architecture", "decisions"],
    "href": "/docs/architecture/decisions",
    "sourceFile": "docs/architecture/decisions.md",
    "section": "Architecture",
    "title": "Architecture decisions (R3)",
    "description": "Summary of R3 architecture decisions including narrowed SE-R3-01 desktop EVM wallet scope.",
    "authority": "repository architecture docs"
  },
  {
    "id": "demo/overview",
    "slug": ["demo", "overview"],
    "href": "/docs/demo/overview",
    "sourceFile": "docs/demo/README.md",
    "section": "Demo",
    "title": "Demo",
    "description": "Walkthrough, video and recorded testnet transactions.",
    "authority": "repository demo docs"
  },
  {
    "id": "demo/demo-script",
    "slug": ["demo", "demo-script"],
    "href": "/docs/demo/demo-script",
    "sourceFile": "docs/demo/demo-script.md",
    "section": "Demo",
    "title": "Walkthrough script",
    "description": "Step-by-step walkthrough covering policy checks, settlement and recovery.",
    "authority": "repository demo docs"
  },
  {
    "id": "demo/proof-index",
    "slug": ["demo", "proof-index"],
    "href": "/docs/demo/proof-index",
    "sourceFile": "docs/demo/proof-index.md",
    "section": "Demo",
    "title": "Proof index",
    "description": "Recorded testnet transactions and open items.",
    "authority": "repository demo docs"
  }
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
  "Architecture",
  "Demo",
];

export interface LoadedDoc {
  spec: DocSpec;
  markdown: string;
  loadedFromDisk: boolean;
  prev: DocSpec | null;
  next: DocSpec | null;
}

const MISSING_DOC_NOTICE = "Documentation file is unavailable on disk for this route.";

export function findRepoRoot(): string {
  const cwd = process.cwd();
  const candidates = [
    cwd,
    path.resolve(/*turbopackIgnore: true*/ cwd, ".."),
    path.resolve(/*turbopackIgnore: true*/ cwd, "../.."),
    path.resolve(/*turbopackIgnore: true*/ cwd, "../../.."),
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

function isContainedInside(rootReal: string, candidateReal: string): boolean {
  return candidateReal === rootReal || candidateReal.startsWith(rootReal + path.sep);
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
  let markdown = MISSING_DOC_NOTICE;

  if (isContainedInside(docsRoot, targetPath) && fs.existsSync(targetPath)) {
    try {
      const rootReal = fs.realpathSync(docsRoot);
      const targetReal = fs.realpathSync(targetPath);
      if (isContainedInside(rootReal, targetReal)) {
        const diskContent = fs.readFileSync(targetReal, "utf8").trim();
        if (diskContent.length > 0) {
          loadedFromDisk = true;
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
    const body = loaded && loaded.loadedFromDisk ? loaded.markdown : "";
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
    const body = loaded && loaded.loadedFromDisk ? loaded.markdown : "";
    const haystack = `${entry.title}\n${entry.section}\n${entry.description}\n${body}`.toLowerCase();
    if (!haystack.includes(normalized)) {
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

const ALLOWED_INTERNAL_PREFIXES = ["/", "#"];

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
  if (!trimmed || trimmed.includes("\\")) {
    return { safe: false, href: null, reason: "Empty or malformed link omitted" };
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

  if (trimmed.includes(":")) {
    return { safe: false, href: null, reason: "Unsupported URI scheme blocked" };
  }

  let decodedRel = trimmed;
  try {
    decodedRel = decodeURIComponent(trimmed);
  } catch {
    return { safe: false, href: null, reason: "Malformed percent-encoding blocked" };
  }
  const baseDir = path.posix.dirname(currentDocSourceFile);
  const [relPath, hashPart] = decodedRel.split("#");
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

function sanitizeDocImageSrc(rawSrc: string): string {
  const trimmed = rawSrc.trim();
  if (!trimmed || /[\u0000-\u001f\u007f]/.test(trimmed) || trimmed.includes("\\")) {
    return "";
  }
  if (trimmed.startsWith("/docs-assets/")) {
    const normalized = path.posix.normalize(trimmed);
    return normalized.startsWith("/docs-assets/") ? normalized : "";
  }
  if (getOrbitraMode() === "TESTNET") {
    try {
      const parsed = new URL(trimmed);
      return parsed.protocol === "https:" ? parsed.toString() : "";
    } catch {
      return "";
    }
  }
  return "";
}

const ALLOWED_MARKDOWN_ELEMENTS = [
  "p",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "a",
  "ul",
  "ol",
  "li",
  "blockquote",
  "pre",
  "code",
  "em",
  "strong",
  "del",
  "hr",
  "br",
  "table",
  "thead",
  "tbody",
  "tr",
  "th",
  "td",
  "img",
  "input",
  "span",
  "sup",
  "sub",
  "section",
];

export interface DocsProps {
  doc: LoadedDoc;
  renderCodeBlock?: (code: string, language: string, key: string) => ReactNode;
}

export function Docs({ doc, renderCodeBlock }: DocsProps): ReactNode {
  let skippedTopHeading = false;
  let codeCounter = 0;

  return createElement(
    "div",
    { className: "orb-markdown" },
    createElement(
      Markdown,
      {
        remarkPlugins: [remarkGfm],
        skipHtml: true,
        allowedElements: ALLOWED_MARKDOWN_ELEMENTS,
        urlTransform: (url: string, key: string) => {
          if (key === "src") {
            return sanitizeDocImageSrc(url);
          }
          if (key === "href") {
            const check = sanitizeDocHref(url, doc.spec.sourceFile);
            return check.safe && check.href ? check.href : "";
          }
          return "";
        },
        components: {
          h1: ({ children }) => {
            if (!skippedTopHeading) {
              skippedTopHeading = true;
              return null;
            }
            return createElement("h2", null, children);
          },
          a: ({ href, children }) => {
            if (!href) {
              return createElement(
                "span",
                { className: "orb-muted", "data-blocked-link": "true" },
                children,
              );
            }
            if (href.startsWith("https://") || href.startsWith("http://")) {
              return createElement(
                "a",
                { href, target: "_blank", rel: "noopener noreferrer" },
                children,
              );
            }
            // Client navigation for site pages, so following a docs link never reloads the app.
            return createElement(href.startsWith("/") ? Link : "a", { href }, children);
          },
          code: ({ className, children }) =>
            createElement(
              "code",
              {
                className: className ?? "orb-mono",
                style: className ? undefined : { overflowWrap: "anywhere", wordBreak: "break-word" },
              },
              children,
            ),
          pre: ({ children }) => {
            codeCounter += 1;
            const blockKey = `code-${codeCounter}`;
            let language = "text";
            let code = "";
            if (isValidElement(children)) {
              const props = children.props as { className?: string; children?: ReactNode };
              if (typeof props.className === "string") {
                const match = props.className.match(/language-([a-zA-Z0-9_+-]+)/);
                if (match) {
                  language = match[1];
                }
              }
              code = String(props.children ?? "").replace(/\n$/, "");
            } else {
              code = String(children ?? "").replace(/\n$/, "");
            }
            if (renderCodeBlock) {
              return renderCodeBlock(code, language, blockKey);
            }
            return createElement(
              "div",
              { className: "orb-code-block" },
              createElement(
                "div",
                { className: "orb-code-header" },
                createElement("span", { className: "orb-mono" }, language),
              ),
              createElement(
                "pre",
                { className: "orb-code-pre" },
                createElement("code", null, code),
              ),
            );
          },
          table: ({ children }) =>
            createElement(
              "div",
              {
                className: "orb-table-wrap",
                tabIndex: 0,
                role: "region",
                "aria-label": `${doc.spec.title} data table`,
                style: { minWidth: 0, maxWidth: "100%", overflowX: "auto", overscrollBehaviorX: "contain" },
              },
              createElement("table", { className: "orb-table" }, children),
            ),
          th: ({ children }) => createElement("th", { scope: "col" }, children),
          input: ({ type, checked }) => {
            if (type !== "checkbox") {
              return null;
            }
            return createElement("input", {
              type: "checkbox",
              checked: Boolean(checked),
              disabled: true,
              readOnly: true,
            });
          },
          img: ({ src, alt }) => {
            if (!src) {
              return null;
            }
            return createElement("img", { src, alt: alt ?? "" });
          },
        },
      },
      doc.markdown,
    ),
  );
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
