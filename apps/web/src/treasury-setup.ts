/**
 * Unsigned testnet transactions that make a web-created treasury able to dispatch CCTP:
 * a rail bound to it, `set_rails`, and USDC on the treasury contract.
 * Same steps as scripts/testnet/wire-cctp-rail.sh. The connected wallet signs each one.
 */
import {
  Account,
  Address,
  BASE_FEE,
  Contract,
  Networks,
  Operation,
  TransactionBuilder,
  nativeToScVal,
  rpc,
  scValToNative,
  xdr,
} from "@stellar/stellar-sdk";

const RPC_URL = "https://soroban-testnet.stellar.org";
/** The rail whose code and provider settings a new rail copies. */
export const CCTP_REFERENCE_RAIL =
  process.env.NEXT_PUBLIC_ORBITRA_CCTP_REFERENCE_RAIL ||
  "CBZVATUBYBWSRUPBHWLKQL3YTVOER3WXQG4UHR4DUS5YVFVQV2YWTA4T";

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

const server = () => new rpc.Server(RPC_URL);

async function build(source: string, operation: xdr.Operation) {
  const account = await server().getAccount(source);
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
  /** The CCTP slot holds a rail bound to this treasury and its epoch. */
  ready: boolean;
  balance: bigint;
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
    ready = railConfigForEpoch(config, epochHex).every((byte, i) => byte === config[i]);
  }
  const balance = scValToNative(
    await read(source, scValToNative(token) as string, "balance", new Address(treasury).toScVal())
  ) as bigint;
  return { ready, balance };
}

/** Constructor arguments for a rail bound to this treasury and its epoch. */
async function railArgs(source: string, treasury: string, epochHex: string): Promise<xdr.ScVal[]> {
  const [provider, token, config] = await Promise.all(
    ["provider", "token", "config"].map((fn) => read(source, CCTP_REFERENCE_RAIL, fn))
  );
  return [
    new Address(treasury).toScVal(),
    provider!,
    token!,
    xdr.ScVal.scvBytes(Buffer.from(railConfigForEpoch(scValToNative(config!) as Uint8Array, epochHex))),
  ];
}

export async function deployRailOperation(source: string, treasury: string, epochHex: string): Promise<xdr.Operation> {
  const instance = await server().getLedgerEntries(new Contract(CCTP_REFERENCE_RAIL).getFootprint());
  const entry = instance.entries[0]?.val;
  const code = entry?.type === "contractData" ? entry.contractData.val : undefined;
  const executable = code?.type === "scvContractInstance" ? code.instance.executable : undefined;
  const wasmHash = executable?.type === "contractExecutableWasm" ? executable.wasmHash : undefined;
  if (!wasmHash) throw new Error("The reference CCTP rail was not found on testnet.");
  return Operation.createCustomContract({
    address: new Address(source),
    wasmHash: Buffer.from(wasmHash.toBytes()),
    constructorArgs: await railArgs(source, treasury, epochHex),
  });
}

/** Deploys the rail, then points the treasury at it. The OFT and ITS slots are sent back unchanged. */
export async function setUpCctpRail(
  admin: string,
  treasury: string,
  epochHex: string,
  sign: SignXdr,
  onStep: (text: string) => void
): Promise<string> {
  const rails = await read(admin, treasury, "rails");
  onStep("Sign 1 of 2: deploy this treasury's CCTP rail.");
  const hash = await run(admin, await deployRailOperation(admin, treasury, epochHex), sign);
  const tx = await server().getTransaction(hash);
  if (tx.status !== "SUCCESS" || !tx.returnValue) throw new Error(`Rail deployed in ${hash}, but its address is unreadable.`);
  const rail = tx.returnValue;
  if (rails.type !== "scvMap" || !rails.map) throw new Error("The treasury's rail slots are unreadable.");
  const next = xdr.ScVal.scvMap(
    rails.map.map((e) => (entryKey(e) === "cctp" ? new xdr.ScMapEntry({ key: e.key, val: rail }) : e))
  );
  onStep("Sign 2 of 2: point the treasury at the new rail.");
  return run(admin, new Contract(treasury).call("set_rails", new Address(admin).toScVal(), next), sign);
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
