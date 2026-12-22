// OrbitraTestWalletStub: a TEST-ONLY stand-in for a Stellar browser extension. It is injected by Playwright, never
// imported by the app. The throwaway key lives in the Node test process and signs SEP-10 login challenges only;
// any other transaction is refused, and nothing is ever submitted.
import { createRequire } from "node:module";
import path from "node:path";
import { webDir } from "./stack.mjs";

const { Keypair, TransactionBuilder } = createRequire(path.join(webDir, "package.json"))("@stellar/stellar-sdk");
export const TESTNET = "Test SDF Network ; September 2015";
export const PUBNET = "Public Global Stellar Network ; September 2015";

export const newKey = () => Keypair.random();

export function signLoginChallenge(keypair, xdr, networkPassphrase) {
  if (networkPassphrase !== TESTNET) throw new Error("test wallet stub: testnet only");
  const tx = TransactionBuilder.fromXDR(xdr, TESTNET);
  const isChallenge = tx.sequence === "0" && tx.operations.length > 0 && tx.operations.every((o) => o.type === "manageData");
  if (!isChallenge) throw new Error("test wallet stub: refused a transaction that is not a SEP-10 login challenge");
  tx.sign(keypair);
  return tx.toXDR();
}

/** Speaks the extension message protocol the installed wallet kit already uses. */
export async function installTestWalletStub(context, keypair) {
  const stub = { keypair, passphrase: TESTNET, reject: false, refused: 0, signed: 0 };
  await context.exposeFunction("__orbitraTestWalletStub", async (msg) => {
    const declined = { apiError: { code: -4, message: "The user rejected this request." } };
    switch (msg.type) {
      case "REQUEST_CONNECTION_STATUS":
        return { isConnected: true };
      case "REQUEST_ALLOWED_STATUS":
      case "SET_ALLOWED_STATUS":
        return { isAllowed: true };
      case "REQUEST_ACCESS":
      case "REQUEST_PUBLIC_KEY":
        return { publicKey: stub.keypair.publicKey() };
      case "REQUEST_NETWORK":
      case "REQUEST_NETWORK_DETAILS":
        return { networkDetails: { network: stub.passphrase === TESTNET ? "TESTNET" : "PUBLIC", networkPassphrase: stub.passphrase } };
      case "SUBMIT_TRANSACTION":
        if (stub.reject) return declined;
        try {
          const signedTransaction = signLoginChallenge(stub.keypair, msg.transactionXdr, msg.networkPassphrase);
          stub.signed += 1;
          return { signedTransaction, signerAddress: stub.keypair.publicKey() };
        } catch (e) {
          stub.refused += 1;
          return { apiError: { code: -1, message: String(e.message) } };
        }
      default:
        return declined;
    }
  });
  await context.addInitScript(() => {
    window.addEventListener("message", async (ev) => {
      if (ev.source !== window || ev.data?.source !== "FREIGHTER_EXTERNAL_MSG_REQUEST") return;
      const { messageId, source: _s, ...msg } = ev.data;
      const reply = await window.__orbitraTestWalletStub(msg);
      // "messagedId" is the spelling the extension API uses.
      window.postMessage({ source: "FREIGHTER_EXTERNAL_MSG_RESPONSE", messagedId: messageId, ...reply }, window.location.origin);
    });
  });
  return stub;
}
