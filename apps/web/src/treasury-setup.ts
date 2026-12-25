/**
 * Readiness and funding of a web-created treasury. The CCTP rail and its Sepolia vault pair are
 * deployed by an operator with scripts/testnet/wire-cctp-rail.sh.
 */
import {
  Account,
  Address,
  BASE_FEE,
  Contract,
  Networks,
  StrKey,
  TransactionBuilder,
  nativeToScVal,
  rpc,
  scValToNative,
  xdr,
} from "@stellar/stellar-sdk";
import { SOROBAN_RPC_URL } from "./submit-xdr.ts";

const SEPOLIA_RPC_URL = "https://ethereum-sepolia-rpc.publicnode.com";
/** The rail whose USDC token the treasury is funded with. */
export const CCTP_REFERENCE_RAIL =
  process.env.NEXT_PUBLIC_ORBITRA_CCTP_REFERENCE_RAIL ||
  "CBXZQJMBIZ5XTGURQMESQWF3GAU6J6AB4ESGMVWE45JK4CAEEXDLMYAS";

/** Signs with the wallet and returns the signed envelope. */
export type SignXdr = (unsignedXdr: string) => Promise<string>;

/** A rail config is bound to one treasury epoch at bytes 68..100 (rail-cctp `parse_config`). */
export function railConfigForEpoch(reference: Uint8Array, epochHex: string): Uint8Array {
  const hex = epochHex.replace(/^0x/, "");
  if (reference.length !== 196 || !/^[0-9a-f]{64}$/i.test(hex) || /^0+$/.test(hex)) {
    throw new Error("This treasury's rail settings cannot be built: unexpected config or epoch.");
  }
  const out = Uint8Array.from(reference);
  for (let i = 0; i < 32; i++) out[68 + i] = parseInt(hex.slice(2 * i, 2 * i + 2), 16);
  return out;
}

/** "12.5" to atomic units of a 7-decimal Stellar asset. */
export function usdcToAtomic(value: string): bigint {
  const m = /^(\d+)(?:\.(\d{1,7}))?$/.exec(value.trim());
  const atomic = m ? BigInt(m[1]!) * 10_000_000n + BigInt((m[2] ?? "").padEnd(7, "0")) : 0n;
  if (atomic <= 0n) throw new Error("Enter a USDC amount above zero with at most 7 decimals.");
  return atomic;
}

const server = () => new rpc.Server(SOROBAN_RPC_URL);

async function build(source: string, operation: xdr.Operation) {
  const account = source === NO_SOURCE ? new Account(source, "0") : await server().getAccount(source);
  return new TransactionBuilder(new Account(account.accountId(), account.sequenceNumber()), {
    fee: BASE_FEE,
    networkPassphrase: Networks.TESTNET,
  })
    .addOperation(operation)
    .setTimeout(180)
    .build();
}

/** Simulates, signs, sends and waits. Resolves with the transaction hash only after SUCCESS. */
async function run(source: string, operation: xdr.Operation, sign: SignXdr): Promise<string> {
  const s = server();
  const prepared = await s.prepareTransaction(await build(source, operation));
  const signed = TransactionBuilder.fromXDR(await sign(prepared.toXDR()), Networks.TESTNET);
  if (!Buffer.from(signed.hash()).equals(Buffer.from(prepared.hash()))) throw new Error("The wallet changed the transaction. Nothing was sent.");
  const sent = await s.sendTransaction(signed);
  if (sent.status !== "PENDING" && sent.status !== "DUPLICATE") {
    throw new Error("The network refused the transaction. Check the balance and try again.");
  }
  const done = await s.pollTransaction(sent.hash, { attempts: 30, sleepStrategy: () => 1500 });
  if (done.status === "SUCCESS") return sent.hash;
  throw new Error(
    done.status === "FAILED"
      ? `Transaction ${sent.hash} failed on chain.`
      : `Transaction ${sent.hash} is not confirmed yet. Check it before sending again.`
  );
}

async function read(source: string, contract: string, fn: string, ...args: xdr.ScVal[]): Promise<xdr.ScVal> {
  const sim = await server().simulateTransaction(await build(source, new Contract(contract).call(fn, ...args)));
  if (!rpc.Api.isSimulationSuccess(sim) || !sim.result) throw new Error(`Could not read ${fn} from ${contract}.`);
  return sim.result.retval;
}

const entryKey = (e: xdr.ScMapEntry) => String(scValToNative(e.key));

export interface RailStatus {
  /** The CCTP rail is bound to this treasury and epoch, and its Sepolia vault mints this treasury's burns. */
  ready: boolean;
  balance: bigint;
}

/** The vault sits at rail config bytes 28..48 of `CONFIG_LEN` 196 (rail-cctp). */
function vaultOf(config: Uint8Array): string {
  if (config.length !== 196) throw new Error("Unexpected rail config length.");
  return `0x${Buffer.from(config.subarray(28, 48)).toString("hex")}`;
}

// Simulation-only source: reads need no funded account or signature.
const NO_SOURCE = StrKey.encodeEd25519PublicKey(Buffer.alloc(32));

/** The Sepolia vault of the treasury's own CCTP rail, as the API resolves it. null = none; throws when unreadable. */
export async function treasuryVault(treasury: string): Promise<string | null> {
  const cctp = (scValToNative(await read(NO_SOURCE, treasury, "rails")) as { cctp?: string | null }).cctp;
  if (!cctp) return null;
  const config = scValToNative(await read(NO_SOURCE, cctp, "config")) as Uint8Array;
  const vault = vaultOf(config);
  // As `vault_from_config`: a zero vault (28..48) or deposit (48..68) means the rail names none.
  return config.subarray(28, 48).some(Boolean) && config.subarray(48, 68).some(Boolean) ? vault : null;
}

/** Whether the vault named in rail config bytes 28..48 answers `sourceTreasury()` with this treasury. */
export async function vaultServes(
  config: Uint8Array,
  treasury: string,
  url = SEPOLIA_RPC_URL,
  send: typeof fetch = fetch
): Promise<boolean> {
  const vault = vaultOf(config);
  const res = await send(url, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "eth_call", params: [{ to: vault, data: "0x0544a73a" }, "latest"] }),
  });
  const { result } = (await res.json()) as { result?: string };
  return result?.toLowerCase() === `0x${Buffer.from(StrKey.decodeContract(treasury)).toString("hex")}`;
}

export async function readTreasurySetup(source: string, treasury: string, epochHex: string): Promise<RailStatus> {
  const [rails, token] = await Promise.all([
    read(source, treasury, "rails"),
    read(source, CCTP_REFERENCE_RAIL, "token"),
  ]);
  const cctp = (scValToNative(rails) as { cctp?: string | null }).cctp;
  let ready = false;
  if (cctp && scValToNative(await read(source, cctp, "treasury")) === treasury) {
    const config = scValToNative(await read(source, cctp, "config")) as Uint8Array;
    ready =
      railConfigForEpoch(config, epochHex).every((byte, i) => byte === config[i]) &&
      (await vaultServes(config, treasury));
  }
  const balance = scValToNative(
    await read(source, scValToNative(token) as string, "balance", new Address(treasury).toScVal())
  ) as bigint;
  return { ready, balance };
}

export async function fundTreasury(from: string, treasury: string, amount: bigint, sign: SignXdr): Promise<string> {
  const token = scValToNative(await read(from, CCTP_REFERENCE_RAIL, "token")) as string;
  return run(
    from,
    new Contract(token).call(
      "transfer",
      new Address(from).toScVal(),
      new Address(treasury).toScVal(),
      nativeToScVal(amount, { type: "i128" })
    ),
    sign
  );
}
