# EVD-11 zkTLS and signed provider evidence for delivery

**Verdict: NO-GO** for releasing payment on either kind of evidence. Each shows where a statement came from. Neither shows that goods arrived. No dispute policy for delivery evidence is approved, and that alone blocks release.

A signed provider record may still be used as one input to the two-source gate in T-B2B09, where contradictory valid evidence opens a dispute. zkTLS is not selected now.

Scope: a synthetic decision model. No carrier, notary or zkTLS prover was run. HMAC stands in for signatures, so the vectors show what a valid check means, not cryptographic strength.

## Comparison

| Question | Signed provider record | zkTLS record of a provider page |
|---|---|---|
| What a valid check shows | The key holder signed these bytes | This server sent these bytes in a TLS session |
| Provider cooperation | Needed: the provider must sign | Not needed |
| Who must be trusted | Provider and its key handling | Provider, certificate authorities, and the notary when the verifier did not take part in the session |
| Main false result | Provider error or a stolen key | Provider error, a notary that colludes with the prover, or misleading redaction |
| Replay | Needs a parcel ID, time and unique ID in the signed bytes | Needs the same, plus session freshness |
| Shows physical delivery | No | No |

TLSNotary's own documents support the trust row. Its FAQ says trust "hinges on the verifier's confidence in the data source (the server) and the validity of any redactions", and that a verifier who did not run the session "must trust in the notary's neutrality" (1). Its introduction says a verifier can require several notaries "to rule out collusion between the Prover and a Notary" (2). The FAQ also states: "TLSNotary currently supports TLS 1.2" with TLS 1.3 "on the roadmap", and that on-chain use works best today through an off-chain verifier (1). On the signed side, RFC 9421 warns that a signature that covers too little can be "replayed at will by an attacker, attached to any HTTP message" (3).

Other zkTLS systems were not reviewed. Their trust models and TLS support are **unverified** here.

## Results

| Case | Parcel arrived | Valid items | Decision |
|---|---|---|---|
| carrier-signed record only | yes | signed | INSUFFICIENT |
| zkTLS record of the carrier page only | yes | zktls | INSUFFICIENT |
| both, from one carrier database | yes | signed, zktls | INSUFFICIENT |
| carrier-signed record only | no | signed | INSUFFICIENT |
| zkTLS record of the carrier page only | no | zktls | INSUFFICIENT |
| both, from one carrier database | no | signed, zktls | INSUFFICIENT |
| both, and the receiver denies delivery | no | signed, zktls, receipt | DISPUTE |
| carrier record and receiver receipt | yes | signed, receipt | THRESHOLD_MET |
| carrier and receiver collude | no | signed, receipt | THRESHOLD_MET |
| carrier record altered after signing | no | none | INSUFFICIENT |
| prover and one notary collude, one notary required | no | zktls | INSUFFICIENT |
| prover and one notary collude, two notaries required | no | none | INSUFFICIENT |
| carrier record and receiver receipt, no dispute policy | yes | signed, receipt | NO_GO |

- The first six rows are three evidence sets, each with the parcel arrived and not arrived. The checks give the same answer both times. The evidence cannot tell the two situations apart.
- A signed record and a zkTLS record from one carrier database are one source, not two.
- A denial by the receiver opens a dispute even though both provider items are valid.
- A receiver receipt adds an independent source. Collusion between carrier and receiver still meets the threshold, so the threshold lowers risk and proves nothing about the goods.
- Two notaries stop the single-notary collusion case. They do not correct a wrong carrier page.

## Conditions to reopen

1. An approved dispute policy for delivery evidence: who may dispute, until when, who decides, and what happens to held funds. T-B2B09 and T-B2B13 hold payment on a conflict but do not set this policy.
2. A named provider with a documented signing key, revocation and replay rules, tested on real signed records.
3. For zkTLS: a chosen protocol, an independent review, a notary trust decision and a check of the provider's terms of use.
4. Product text that says "carrier reports delivered", never "delivery proven".

## Reproduce

Python 3 standard library only. This prints nothing when the vector matches:

```bash
awk '/^```python/{f=1;next}/^```/{f=0}f' docs/research/EVD-11.md | python3 - | diff - tests/e06/EVD-11.json
```

```python
import hashlib, hmac, json

# HMAC stands in for a signature here. It shows what a valid check means, not real cryptography,
# and no zkTLS prover, notary or carrier was run.
KEYS = {"carrier": b"k-carrier", "notary-1": b"k-notary-1", "notary-2": b"k-notary-2", "receiver": b"k-receiver"}
sign = lambda who, msg: hmac.new(KEYS[who], msg.encode(), hashlib.sha256).hexdigest()

def item(kind, claim, signers, upstream, altered=False):
    msg = f"{kind}|parcel-1|{claim}"
    sigs = {s: sign(s, msg) for s in signers}
    return {"kind": kind, "claim": "DELIVERED" if altered else claim, "sigs": sigs, "upstream": upstream}

def valid(e, notaries):
    msg = f"{e['kind']}|parcel-1|{e['claim']}"
    ok = {s for s, sig in e["sigs"].items() if hmac.compare_digest(sig, sign(s, msg))}
    if e["kind"] == "zktls":
        return len(ok & {"notary-1", "notary-2"}) >= notaries
    return ({"signed": "carrier", "receipt": "receiver"}[e["kind"]]) in ok

def decide(evidence, notaries=1, dispute_policy=True):
    if not dispute_policy:
        return "NO_GO"
    good = [e for e in evidence if valid(e, notaries)]
    if len({e["claim"] for e in good}) > 1:
        return "DISPUTE"
    # Two copies of one upstream record are one source.
    return "THRESHOLD_MET" if len({e["upstream"] for e in good}) >= 2 else "INSUFFICIENT"

signed = item("signed", "DELIVERED", ["carrier"], "carrier-db")
zktls = item("zktls", "DELIVERED", ["notary-1"], "carrier-db")
receipt = item("receipt", "DELIVERED", ["receiver"], "receiver")
denial = item("receipt", "NOT_DELIVERED", ["receiver"], "receiver")
C = []
def case(name, parcel_arrived, evidence, **kw):
    C.append({"name": name, "parcelArrived": parcel_arrived,
              "validItems": [e["kind"] for e in evidence if valid(e, kw.get("notaries", 1))],
              "decision": decide(evidence, **kw)})

for arrived in (True, False):
    case("carrier-signed record only", arrived, [signed])
    case("zkTLS record of the carrier page only", arrived, [zktls])
    case("both, from one carrier database", arrived, [signed, zktls])
case("both, and the receiver denies delivery", False, [signed, zktls, denial])
case("carrier record and receiver receipt", True, [signed, receipt])
case("carrier and receiver collude", False, [signed, receipt])
case("carrier record altered after signing", False, [item("signed", "IN_TRANSIT", ["carrier"], "carrier-db", True)])
fake = item("zktls", "DELIVERED", ["notary-1"], "carrier-db")  # the page never said this
case("prover and one notary collude, one notary required", False, [fake])
case("prover and one notary collude, two notaries required", False, [fake], notaries=2)
case("carrier record and receiver receipt, no dispute policy", True, [signed, receipt], dispute_policy=False)

arrived = {c["name"]: c for c in C[:3]}
missing = {c["name"]: c for c in C[3:6]}
same = all((arrived[n]["validItems"], arrived[n]["decision"]) == (missing[n]["validItems"], missing[n]["decision"]) for n in arrived)
print(json.dumps({"case": "V-EVD-11", "synthetic": True, "liveProof": False,
    "signatureStandIn": "HMAC-SHA256", "cases": C,
    "sameEvidenceWhetherOrNotTheParcelArrived": same,
    "approvedDisputePolicy": False, "release": "NO_GO"}, indent=1))
```

## Sources

All accessed 2026-12-22.

1. TLSNotary FAQ, https://tlsnotary.org/docs/faq
2. TLSNotary introduction, https://tlsnotary.org/docs/intro
3. RFC 9421, HTTP Message Signatures, section 7.2.2, https://www.rfc-editor.org/rfc/rfc9421.html

Local only, TRIAL pending, no live proof. Deferred: development stage, external verification pending.
