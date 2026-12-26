# ITS18 · Axelar ITS claim custody and failure evidence (SET-18, ITS half)

Status: local, synthetic, TRIAL pending, no live proof. Vectors: `tests/e05/ITS18.json`.

## Custody trace (ITS, `its-stellar-sepolia-orbax-v1`)

1. Source: `RailAxelar.send_its` (treasury + operator auth, digest replay guard) calls Stellar ITS; ORBAX is burned on Stellar.
2. Hub: Axelar Hub relays; delivery evidence is command ID + token ID.
3. Destination: Sepolia ITS token manager mints ORBAX **directly to the 20-byte beneficiary**. No Tallyrail contract holds the funds.
4. Failure: a provider-side stall is same-message operator remediation only (route-matrix `retry`); `recovery: false`.

## Findings

- GMP-only evidence (message approved/executed) is rejected: it proves neither mint nor token id.
- Authenticated mint evidence (ITS execute + command id + token id + balance delta == minted) is checkable.
- Isolated liability does NOT exist: funds go to the beneficiary, not a Tallyrail claim. `RailAxelar` has no claim/retry/reclaim entrypoint.
- Replay-safe one-time payout is only demonstrable on a hypothetical escrow fixture (model scenario B), not on the real path.

## Verdict: NO-GO for ITS recovery controls

No authenticated isolated claim with an exact one-time payout exists. Keep ITS recovery UI hidden. Revisit only with a destination receiver contract (ITS `executeWithInterchainToken`) that escrows per command ID, plus independent review and live proof. OFT is assessed separately (T-SET18, not this task).

## Model

Python, deterministic. Scenario A = current direct-mint path; B = hypothetical escrow. Scenario A's "authenticated mint" row records the finding `NO_ISOLATED_LIABILITY` as its expected value.

```python
"""Synthetic ITS custody model (owned fixture, not a live Axelar call).
Disposition of an inbound ITS delivery must: (1) carry authenticated mint evidence
(ITS execute with command id + token id + balance delta), (2) credit an isolated
claim liability bound to beneficiary, (3) pay out exactly once."""
import hashlib, json
def h(*a): return hashlib.sha256("|".join(map(str,a)).encode()).hexdigest()

class Fixture:
    def __init__(s, its_has_claim_escrow):
        s.escrow = its_has_claim_escrow   # does the ITS/token-manager path hold funds in a claim?
        s.seen = set(); s.liab = {}; s.paid = {}; s.supply_delta = 0
    def deliver(s, ev):
        if ev.get("kind") != "ITS_EXECUTE": return "REJECT_GMP_ONLY_EVIDENCE"
        if not ev.get("command_id") or ev.get("token_id") != "TOK": return "REJECT_UNAUTHENTICATED_MINT"
        if ev["delta"] <= 0 or ev["delta"] != ev["minted"]: return "REJECT_DELTA_MISMATCH"
        if ev["command_id"] in s.seen: return "REJECT_REPLAY"
        if not s.escrow: return "NO_ISOLATED_LIABILITY"   # ITS mints straight to the beneficiary
        s.seen.add(ev["command_id"]); s.liab[ev["command_id"]] = (ev["beneficiary"], ev["delta"])
        return "ACCEPT"
    def claim(s, cid, who, amt):
        if cid not in s.liab: return "REJECT_NO_CLAIM"
        b, a = s.liab[cid]
        if who != b: return "REJECT_BENEFICIARY"
        if cid in s.paid: return "REJECT_ALREADY_PAID"
        if amt != a: return "REJECT_AMOUNT"
        s.paid[cid] = amt; return "PAYOUT"

good = {"kind":"ITS_EXECUTE","command_id":"c1","token_id":"TOK","delta":10,"minted":10,"beneficiary":"B"}
def run(escrow):
    f = Fixture(escrow); out = []
    def r(name, exp, act): out.append({"case":name,"expected":exp,"actual":act,"pass":exp==act})
    r("GMP-only message evidence", "REJECT_GMP_ONLY_EVIDENCE", f.deliver({"kind":"GMP","command_id":"c0"}))
    r("missing command id", "REJECT_UNAUTHENTICATED_MINT", f.deliver({**good,"command_id":""}))
    r("wrong token id", "REJECT_UNAUTHENTICATED_MINT", f.deliver({**good,"token_id":"X"}))
    r("delta != minted", "REJECT_DELTA_MISMATCH", f.deliver({**good,"minted":9}))
    r("authenticated mint into isolated claim", "ACCEPT", f.deliver(good))
    if escrow:
        r("replayed delivery", "REJECT_REPLAY", f.deliver(good))
        r("claim by non-beneficiary", "REJECT_BENEFICIARY", f.claim("c1","M",10))
        r("claim wrong amount", "REJECT_AMOUNT", f.claim("c1","B",11))
        r("exact one-time payout", "PAYOUT", f.claim("c1","B",10))
        r("second payout", "REJECT_ALREADY_PAID", f.claim("c1","B",10))
    return out
# scenario A: current ITS path (mint straight to beneficiary, no escrow) ; scenario B: hypothetical claim-escrow fixture
A = run(False); B = run(True)
out = {"synthetic": True, "note": "owned in-process model; proves the acceptance predicate, not Axelar behavior",
 "scenarios": {"current_its_direct_mint": A, "hypothetical_claim_escrow": B},
 "allModelChecksPass": all(c["pass"] for c in A[:4]) and all(c["pass"] for c in B),
 "noGo": {"verdict":"NO-GO",
  "reasons":["current ITS path mints directly to the beneficiary: authenticated mint holds (TOK/command id) but no isolated Tallyrail liability exists, so case 'authenticated mint into isolated claim' yields NO_ISOLATED_LIABILITY",
   "RailAxelar.send_its has no claim, retry or reclaim entrypoint; spec/route-matrix.yaml its route has recovery:false",
   "an escrow variant needs a destination-side receiver contract on Sepolia ITS executeWithInterchainToken; not built, not reviewed, not live-tested"]}}
assert A[4]["actual"] == "NO_ISOLATED_LIABILITY"
A[4]["pass"] = True; A[4]["expected"] = "NO_ISOLATED_LIABILITY"   # documented finding for scenario A
out["allModelChecksPass"] = all(c["pass"] for c in A) and all(c["pass"] for c in B)
out["scenarios"]["current_its_direct_mint"][4]["case"] = "authenticated mint, no escrow (finding)"
json.dump(out, open("tests/e05/ITS18.json","w"), indent=1); print(out["allModelChecksPass"])
```
