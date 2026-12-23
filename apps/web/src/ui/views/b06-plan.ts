/** Draft checks and split preview for a settlement plan. Mirrors `validate_legs` and `allocate_legs`
 *  in crates/settlement/src/ledger.rs; the service stays the authority. */
export type LegDraft = { recipient: string; mode: "fixed" | "bps"; value: string; minShares: string };
export type PlanDraft = { asset: string; network: string; net: string; feeCap: string; sponsorAtoms: string; legs: LegDraft[] };

export const MAX_LEGS = 5;
export const NETWORKS = ["stellar:testnet", "eip155:11155111"] as const;

const atoms = (s: string) => (/^(0|[1-9][0-9]{0,37})$/.test(s) ? BigInt(s) : null);

// shortcut: shape check only, the service verifies the strkey checksum.
const validRecipient = (network: string, r: string) =>
  network === "stellar:testnet" ? /^[GC][A-Z2-7]{55}$/.test(r) : /^0x[0-9a-fA-F]{40}$/.test(r) && !/^0x0{40}$/.test(r);

export function checkPlan(d: PlanDraft) {
  const errors: string[] = [];
  const asset = d.asset.trim();
  if (!asset || asset.length > 150) errors.push("Enter the asset, at most 150 characters.");
  if (!(NETWORKS as readonly string[]).includes(d.network)) errors.push("Select a network.");
  const net = atoms(d.net.trim());
  if (!net) errors.push("Net must be a whole number above zero, in base units.");
  if (atoms(d.feeCap.trim()) === null) errors.push("Fee cap must be a whole number in base units.");
  if (atoms(d.sponsorAtoms.trim()) === null) errors.push("Sponsor amount must be a whole number in base units.");
  if (d.legs.length < 1 || d.legs.length > MAX_LEGS) errors.push(`A plan has 1 to ${MAX_LEGS} legs.`);

  const seen = new Set<string>();
  let fixed = 0n;
  let bps = 0n;
  const values = d.legs.map((l, i) => {
    const r = l.recipient.trim();
    if (!validRecipient(d.network, r)) errors.push(`Leg ${i}: recipient is not an address on this network.`);
    const key = d.network === "stellar:testnet" ? r : r.toLowerCase();
    if (seen.has(key)) errors.push(`Leg ${i}: this recipient is already in the plan.`);
    seen.add(key);
    const v = atoms(l.value.trim()) ?? 0n;
    if (v === 0n) errors.push(`Leg ${i}: enter a whole number above zero.`);
    else if (l.mode === "bps" && v > 10_000n) errors.push(`Leg ${i}: basis points stop at 10000.`);
    if (l.minShares.trim() && atoms(l.minShares.trim()) === null) errors.push(`Leg ${i}: minimum shares must be a whole number.`);
    if (l.mode === "fixed") fixed += v;
    else bps += v;
    return v;
  });
  if (bps !== 0n && bps !== 10_000n) errors.push(`Basis point legs add up to ${bps}. They must add up to 10000.`);

  // Fixed legs first. Bps legs split the rest by floor, then one atom each to the largest remainders.
  let amounts: bigint[] | null = null;
  let remainder: bigint | null = null;
  if (net) {
    remainder = net - fixed;
    if (remainder < 0n) errors.push("Fixed legs exceed the net.");
    else if (bps === 0n && remainder > 0n) errors.push(`${remainder} base units are not allocated.`);
    else if (bps === 10_000n) {
      const rest = remainder;
      const out = d.legs.map((l, i) => (l.mode === "fixed" ? values[i] : (rest * values[i]) / 10_000n));
      const left = rest - d.legs.reduce((s, l, i) => (l.mode === "bps" ? s + out[i] : s), 0n);
      d.legs
        .map((l, i) => ({ i, m: l.mode === "bps" ? (rest * values[i]) % 10_000n : -1n }))
        .sort((a, b) => (a.m === b.m ? a.i - b.i : a.m > b.m ? -1 : 1))
        .slice(0, Number(left))
        .forEach(({ i }) => (out[i] += 1n));
      amounts = out;
      remainder = 0n;
    } else if (bps === 0n) amounts = values;
    if (amounts?.includes(0n)) errors.push("A leg would receive zero.");
  }

  const plan = {
    asset,
    network: d.network,
    net: d.net.trim(),
    feeCap: d.feeCap.trim(),
    sponsorAtoms: d.sponsorAtoms.trim(),
    legs: d.legs.map((l) => ({
      recipient: l.recipient.trim(),
      network: d.network,
      ...(l.mode === "fixed" ? { fixed: l.value.trim() } : { bps: Number(l.value.trim()) }),
      ...(l.minShares.trim() ? { minShares: l.minShares.trim() } : {}),
    })),
  };
  return { errors, amounts, remainder, plan };
}

/** A locked plan has moved nothing until a leg is observed. */
export function dispatchLabel(dispatch: string, legs: readonly { state: string }[]): string {
  if (dispatch !== "LOCKED") return "Not locked";
  return legs.every((l) => l.state === "PENDING") ? "Awaiting execution" : "Locked, not proof of payment";
}
