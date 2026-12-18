#!/usr/bin/env node
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

const sdkPath =
  process.env.ORBITRA_STELLAR_SDK_PATH ||
  path.resolve(process.cwd(), "node_modules/@stellar/stellar-sdk/lib/index.js");
if (!fs.existsSync(sdkPath)) {
  console.error(
    `Missing @stellar/stellar-sdk at ${sdkPath}. Set ORBITRA_STELLAR_SDK_PATH or install @stellar/stellar-sdk.`
  );
  process.exit(1);
}
const sdk = await import(pathToFileURL(sdkPath).href);
const { Address, Keypair, Operation, TransactionBuilder, rpc, scValToNative, nativeToScVal, xdr } = sdk;

const RPC_URL = process.env.ORBITRA_SOROBAN_RPC_URL || "https://soroban-testnet.stellar.org";
const PASSPHRASE = "Test SDF Network ; September 2015";
const ITS_CONTRACT = "CC7LAC4S7KAPIM26WKWFSOXWLNLSG7EXTC2EVY2H2UPKSTX3Z2A7M5YP";
const XLM_SAC = "CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC";
const SEPOLIA_CHAIN = "ethereum-sepolia";
const SEPOLIA_ITS = "0xB5FB4BE02232B1bBA4dC8f81dc24C26980dE9e3C";

const ADMIN_ID = process.env.STELLAR_ADMIN_IDENTITY || "orb-admin";
const EPOCH_HEX = (
  process.env.ORBITRA_EPOCH ||
  "0x1111111111111111111111111111111111111111111111111111111111111111"
).replace(/^0x/i, "");

function deriveItsSaltBytes() {
  const preimage = Buffer.concat([Buffer.from("ORBITRA/ITS/1", "utf8"), Buffer.from(EPOCH_HEX, "hex")]);
  return createHash("sha256").update(preimage).digest();
}

function getIdentityKeypair(identity) {
  const secret = execFileSync("stellar", ["keys", "secret", identity], { encoding: "utf8" }).trim();
  return Keypair.fromSecret(secret);
}

const server = new rpc.Server(RPC_URL);

async function simRead(contractId, method, args, sourcePub) {
  const acct = await server.getAccount(sourcePub);
  const op = Operation.invokeHostFunction({
    func: xdr.HostFunction.hostFunctionTypeInvokeContract(
      new xdr.InvokeContractArgs({
        contractAddress: new Address(contractId).toScAddress(),
        functionName: method,
        args,
      })
    ),
    auth: [],
  });
  const tx = new TransactionBuilder(acct, { fee: "100", networkPassphrase: PASSPHRASE })
    .addOperation(op)
    .setTimeout(30)
    .build();
  const sim = await server.simulateTransaction(tx);
  if (rpc.Api.isSimulationError(sim)) {
    throw new Error(`simulate ${contractId}::${method} failed: ${sim.error}`);
  }
  return sim.result ? scValToNative(sim.result.retval) : null;
}

async function sendInvoke(contractId, method, args, signerKeypairs) {
  const payer = signerKeypairs[0];
  const acct = await server.getAccount(payer.publicKey());
  const op = Operation.invokeHostFunction({
    func: xdr.HostFunction.hostFunctionTypeInvokeContract(
      new xdr.InvokeContractArgs({
        contractAddress: new Address(contractId).toScAddress(),
        functionName: method,
        args,
      })
    ),
    auth: [],
  });
  let tx = new TransactionBuilder(acct, { fee: "1000000", networkPassphrase: PASSPHRASE })
    .addOperation(op)
    .setTimeout(60)
    .build();
  tx = await server.prepareTransaction(tx);
  for (const kp of signerKeypairs) {
    tx.sign(kp);
  }
  const sent = await server.sendTransaction(tx);
  if (sent.status === "ERROR") {
    throw new Error(`sendTransaction ${method} rejected: ${JSON.stringify(sent)}`);
  }
  for (let i = 0; i < 45; i++) {
    const res = await server.getTransaction(sent.hash);
    if (res.status === "SUCCESS") {
      let retval = null;
      try {
        if (res.returnValue) retval = scValToNative(res.returnValue);
      } catch {}
      return { hash: sent.hash, retval, ledger: res.ledger };
    }
    if (res.status === "FAILED") {
      throw new Error(`tx ${sent.hash} FAILED on ledger`);
    }
    await new Promise((r) => setTimeout(r, 1500));
  }
  throw new Error(`tx ${sent.hash} timed out awaiting finality`);
}

function makeTokenMetadataScVal(decimal, name, symbol) {
  return xdr.ScVal.scvMap([
    new xdr.ScMapEntry({
      key: xdr.ScVal.scvSymbol("decimal"),
      val: xdr.ScVal.scvU32(decimal),
    }),
    new xdr.ScMapEntry({
      key: xdr.ScVal.scvSymbol("name"),
      val: xdr.ScVal.scvString(name),
    }),
    new xdr.ScMapEntry({
      key: xdr.ScVal.scvSymbol("symbol"),
      val: xdr.ScVal.scvString(symbol),
    }),
  ]);
}

function makeGasTokenScVal(xlmAmount) {
  return xdr.ScVal.scvMap([
    new xdr.ScMapEntry({
      key: xdr.ScVal.scvSymbol("address"),
      val: new Address(XLM_SAC).toScVal(),
    }),
    new xdr.ScMapEntry({
      key: xdr.ScVal.scvSymbol("amount"),
      val: nativeToScVal(BigInt(xlmAmount), { type: "i128" }),
    }),
  ]);
}

async function ethCall(sepoliaRpc, to, data) {
  const res = await fetch(sepoliaRpc, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "eth_call", params: [{ to, data }, "latest"] }),
  });
  const j = await res.json();
  if (j.error) throw new Error(`eth_call error: ${JSON.stringify(j.error)}`);
  return j.result;
}

const cmd = process.argv[2] || "status";
const adminKp = getIdentityKeypair(ADMIN_ID);
const adminAddr = adminKp.publicKey();
const salt = deriveItsSaltBytes();
const saltSc = nativeToScVal(salt, { type: "bytes" });
const adminSc = new Address(adminAddr).toScVal();

const tokenIdRaw = await simRead(ITS_CONTRACT, "interchain_token_id", [adminSc, saltSc], adminAddr);
const tokenIdHex = "0x" + Buffer.from(tokenIdRaw).toString("hex");
let stellarTokenAddr = null;
try {
  stellarTokenAddr = await simRead(
    ITS_CONTRACT,
    "registered_token_address",
    [nativeToScVal(Buffer.from(tokenIdRaw), { type: "bytes" })],
    adminAddr
  );
} catch {}

if (cmd === "status") {
  console.log(
    JSON.stringify(
      {
        admin: adminAddr,
        saltHex: "0x" + salt.toString("hex"),
        tokenIdHex,
        stellarTokenAddr,
      },
      null,
      2
    )
  );
  process.exit(0);
}

if (cmd === "deploy-token") {
  if (stellarTokenAddr) {
    console.log(JSON.stringify({ alreadyDeployed: true, tokenIdHex, stellarTokenAddr }));
    process.exit(0);
  }
  const initialSupply = BigInt(process.argv[3] || "10000000"); // 10.000000 ORBAX
  const out = await sendInvoke(
    ITS_CONTRACT,
    "deploy_interchain_token",
    [
      adminSc,
      saltSc,
      makeTokenMetadataScVal(6, "Orbitra Axelar Token", "ORBAX"),
      nativeToScVal(initialSupply, { type: "i128" }),
      xdr.ScVal.scvVoid(),
    ],
    [adminKp]
  );
  stellarTokenAddr = await simRead(
    ITS_CONTRACT,
    "registered_token_address",
    [nativeToScVal(Buffer.from(tokenIdRaw), { type: "bytes" })],
    adminAddr
  );
  console.log(JSON.stringify({ txHash: out.hash, tokenIdHex, stellarTokenAddr }, null, 2));
  process.exit(0);
}

if (cmd === "deploy-remote") {
  const gasStroops = BigInt(process.argv[3] || "2500000"); // 0.25 XLM for relayer
  const out = await sendInvoke(
    ITS_CONTRACT,
    "deploy_remote_interchain_token",
    [adminSc, saltSc, nativeToScVal(SEPOLIA_CHAIN, { type: "string" }), makeGasTokenScVal(gasStroops)],
    [adminKp]
  );
  console.log(JSON.stringify({ txHash: out.hash, tokenIdHex, stellarTokenAddr, gasStroops: gasStroops.toString() }, null, 2));
  process.exit(0);
}

if (cmd === "transfer") {
  const to = process.argv[3];
  const amount = BigInt(process.argv[4] || "5000000");
  if (!stellarTokenAddr || !to) {
    throw new Error("Missing stellar ORBAX token or recipient address");
  }
  const out = await sendInvoke(
    stellarTokenAddr,
    "transfer",
    [adminSc, new Address(to).toScVal(), nativeToScVal(amount, { type: "i128" })],
    [adminKp]
  );
  console.log(JSON.stringify({ txHash: out.hash, token: stellarTokenAddr, to, amount: amount.toString() }, null, 2));
  process.exit(0);
}

if (cmd === "check-sepolia") {
  const sepoliaRpc = process.env.ORBITRA_SEPOLIA_RPC_URL;
  if (!sepoliaRpc) throw new Error("Set ORBITRA_SEPOLIA_RPC_URL");
  // selectors matching crates/rail-axelar/src/registration.rs
  const tidClean = tokenIdHex.slice(2);
  const addrRes = await ethCall(sepoliaRpc, SEPOLIA_ITS, "0x9b50b531" + tidClean); // keccak("interchainTokenAddress(bytes32)")[0..4] = 0x9b50b531? compute cleanly via viem or check validTokenManagerAddress
  const tmRes = await ethCall(sepoliaRpc, SEPOLIA_ITS, "0x49d4a119" + tidClean);
  console.log(JSON.stringify({ tokenIdHex, sepoliaTokenRaw: addrRes, sepoliaTokenManagerRaw: tmRes }, null, 2));
  process.exit(0);
}

throw new Error(`Unknown subcommand: ${cmd}`);
