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

// The `BoundIntent` fields in `ORBITRA/INTENT/1` order: name, ScVal tag, fixed length (0: length-prefixed).
const INTENT_FIELDS = (
  "epoch:13:32 org:13:16 treasury:18:0 network_hash:13:32 version:3:4 policy_hash:13:32 proposer:18:0 " +
  "grant_id:13:32 route:3:4 chain_id:5:8 source_asset:13:0 destination_asset:13:0 gross:10:16 " +
  "beneficiary:13:20 action:3:4 handler:13:20 minimum:10:16 fee_cap:10:16 native_cap:10:16 " +
  "quote_hash:13:32 nonce:13:32 deadline:5:8"
).split(" ").map((f) => f.split(":") as [string, string, string]);

const refuse = (what: string) => new Error(`Refusing to sign: ${what}.`);

function strkey(version: number, id: Uint8Array): Uint8Array {
  const data = [version, ...id];
  let crc = 0;
  for (const b of data) {
    crc ^= b << 8;
    for (let i = 0; i < 8; i++) crc = ((crc << 1) ^ (crc & 0x8000 ? 0x1021 : 0)) & 0xffff;
  }
  const bits = [...data, crc & 0xff, crc >> 8].map((b) => b.toString(2).padStart(8, "0")).join("");
  return Uint8Array.from(bits.match(/.{5}/g) ?? [], (q) => "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".charCodeAt(parseInt(q, 2)));
}

type ScValue = { tag: number; data: Uint8Array; map?: Map<string, ScValue> };

/** Reads the XDR `ScVal` kinds that `reserve` arguments use; `data` is what the digest hashes. */
function reader(raw: Uint8Array, start: number) {
  let at = start;
  const take = (n: number) => {
    if (at + n > raw.length) throw refuse("unreadable intent");
    at += n;
    return raw.subarray(at - n, at);
  };
  const u32 = () => take(4).reduce((n, b) => n * 256 + b, 0);
  const value = (depth: number): ScValue => {
    const tag = u32();
    if (tag === 1) return { tag, data: take(0) };
    if (tag === 3) return { tag, data: take(4) };
    if (tag === 5) return { tag, data: take(8) };
    if (tag === 10) return { tag, data: take(16) };
    if (tag === 13 || tag === 15) {
      const n = u32();
      return { tag, data: take(n + ((4 - (n % 4)) % 4)).subarray(0, n) };
    }
    if (tag === 18) {
      const kind = u32();
      if (kind === 1) return { tag, data: strkey(0x10, take(32)) };
      if (kind === 0 && u32() === 0) return { tag, data: strkey(0x30, take(32)) };
    }
    if (tag === 17 && depth === 0 && u32() === 1) {
      const map = new Map<string, ScValue>();
      for (let n = u32(); n > 0; n--) {
        const key = value(1);
        if (key.tag !== 15) throw refuse("unreadable intent");
        map.set(String.fromCharCode(...key.data), value(1));
      }
      return { tag, data: take(0), map };
    }
    throw refuse("unreadable intent");
  };
  return { u32, value: () => value(0), done: () => at === raw.length };
}

async function sha256(data: Uint8Array<ArrayBuffer>): Promise<Uint8Array<ArrayBuffer>> {
  return new Uint8Array(await crypto.subtle.digest("SHA-256", data));
}

/** `ORBITRA/INTENT/1` digest (`0x` hex) of the `BoundIntent` argument. */
async function argumentDigest(intent: ScValue): Promise<string> {
  if (intent.map?.size !== INTENT_FIELDS.length) throw refuse("unreadable intent");
  const out = Array.from("ORBITRA/INTENT/1\0", (c) => c.charCodeAt(0));
  for (const [name, tag, length] of INTENT_FIELDS) {
    const field = intent.map.get(name);
    if (!field || field.tag !== Number(tag) || (length !== "0" && field.data.length !== Number(length))) {
      throw refuse("unreadable intent");
    }
    const n = field.data.length;
    if (length === "0") out.push((n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255);
    out.push(...field.data);
  }
  return "0x" + Array.from(await sha256(Uint8Array.from(out)), (b) => b.toString(16).padStart(2, "0")).join("");
}

/**
 * The 32 bytes to sign, only when `preimage` (base64 HashIDPreimage) calls `reserve` of the intent with
 * `intentDigest` on your treasury contract on Stellar testnet, with no sub-invocations.
 */
export async function reserveSigningHash(
  preimage: string,
  treasuryContract: string,
  intentDigest: string,
): Promise<Uint8Array<ArrayBuffer>> {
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
    throw refuse("not reserve on your treasury contract on testnet");
  }
  const args = reader(raw, 100);
  if (args.u32() !== 2) throw refuse("unexpected arguments");
  args.value();
  const intent = args.value();
  if (args.u32() !== 0 || !args.done()) throw refuse("unexpected sub-invocations");
  if ((await argumentDigest(intent)) !== intentDigest) throw refuse("the arguments describe another intent");
  return sha256(raw);
}
