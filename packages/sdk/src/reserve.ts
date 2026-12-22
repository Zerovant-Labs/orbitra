// D-079(c): check what a proposer is about to authorize. The key stays with the caller.

// SHA-256 of "Test SDF Network ; September 2015".
const TESTNET_ID = "cee0302d59844d32bdca915c8203dd44b33fbb7edc19051ea37abedf28ecd472";

function contractId(strkey: string): string {
  const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
  if (!/^C[A-Z2-7]{55}$/.test(strkey)) throw new Error("Refusing to sign: invalid treasury contract.");
  const bits = [...strkey].map((c) => alphabet.indexOf(c).toString(2).padStart(5, "0")).join("");
  // Skip the version byte; the 2 checksum bytes follow the 32 id bytes.
  return (bits.slice(8, 8 + 256).match(/.{8}/g) ?? []).map((b) => parseInt(b, 2).toString(16).padStart(2, "0")).join("");
}

/**
 * The 32 bytes to sign, only when `preimage` (base64 HashIDPreimage) calls `reserve` on your treasury
 * contract on Stellar testnet. Host authorization under that root can only reach calls `reserve`
 * itself makes. It does not check which intent the arguments describe.
 */
export async function reserveSigningHash(preimage: string, treasuryContract: string): Promise<Uint8Array<ArrayBuffer>> {
  const raw = Uint8Array.from(atob(preimage), (c) => c.charCodeAt(0));
  const hex = (from: number, to: number) =>
    Array.from(raw.subarray(from, to), (b) => b.toString(16).padStart(2, "0")).join("");
  // type 9 | network 32 | nonce 8 | expiry 4 | contract fn 0 | contract address 1 | id | "reserve"
  if (
    hex(0, 4) !== "00000009" ||
    hex(4, 36) !== TESTNET_ID ||
    hex(48, 56) !== "0000000000000001" ||
    hex(56, 88) !== contractId(treasuryContract) ||
    hex(88, 100) !== "000000077265736572766500"
  ) {
    throw new Error("Refusing to sign: not reserve on your treasury contract on testnet.");
  }
  return new Uint8Array(await crypto.subtle.digest("SHA-256", raw));
}
