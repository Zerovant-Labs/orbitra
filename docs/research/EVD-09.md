# EVD-09 payroll privacy: amount, timing and graph linkage

**Verdict: NO-GO.** Tallyrail makes no anonymity or privacy promise for payroll. Persistent linkage was measured and no independent privacy review exists. Either reason alone blocks a release.

Scope: a synthetic model with a declared baseline. No real employee, payment, network call or contract was used. The numbers describe this model only, not a real payroll.

## What is public

Stellar states: "Stellar is a public blockchain: every transaction is recorded onchain and visible to anyone." (1) A normal payment therefore shows payer, recipient, amount and time. Role checks in the API (T-B2B12) protect the names and payslips that Tallyrail stores. They do not hide the payment itself.

## Method

40 employees, 12 periods, fixed seed. An observer tries to match each payment to the same person's payment one period later, using only what stays visible. Equal candidates count as a uniform guess, so the result is an exact probability. A blind guess scores 250 bps (2.5%). Linkage counts as persistent above twice that.

## Results

| Observer sees | Correct links | Persistent |
|---|---|---|
| stable address (the verified payee model) | 100.00% | yes |
| new address, exact amount visible | 67.24% | yes |
| new address, amount in 500 USDC bands | 24.99% | yes |
| new address, amount hidden, fixed order, 2 s jitter | 100.00% | yes |
| new address, amount hidden, fixed order, 60 s jitter | 10.00% | yes |
| new address, amount hidden, random order | 2.50% | no |
| as above, half sweep to a fixed address | 52.50% | yes |
| nothing visible | 2.50% | no |

- **Amount.** A new address each period does not help while exact salaries repeat. Bands of 500 USDC still leave a persistent link.
- **Timing.** Hiding the amount does not help if the batch keeps its order. Random order removes this signal in the model.
- **Graph.** One later payment to a fixed own address undoes the other measures for that person.
- **Revocation.** A reader who saw period 0 with names and then lost access still names 64.31% of payments in period 1 and 70.37% in period 11 by amount alone. Revocation stops further reads. It cannot recall what was read.

The two rows at the blind-guess level need hidden amounts, a new address per period and random order together. Tallyrail has none of these. The model leaves out payer address, employee count, join and leave dates, fees, network metadata and exchange records, which all add linkage. A low row is not evidence of anonymity.

## Options seen

Stellar documents two approaches. Its page says of pools: "Deposits and withdrawals into the pool are visible onchain", and calls Stellar Private Payments "a developer preview". It says Confidential Tokens keep balances and transaction amounts private "while keeping the sender and receiver’s addresses publicly visible onchain" (1), so the graph signal remains. **Unverified:** mainnet status and audit status of both were not checked. Neither option was run here.

## Conditions to reopen

1. An independent privacy review of the exact design.
2. Linkage at the blind-guess level for amount, timing and graph together, measured on that design.
3. Product text that states what stays public and that revocation does not recall copies.
4. An approved rule on who may view amounts for audit.

## Reproduce

Python 3 standard library only. This prints nothing when the vector matches:

```bash
awk '/^```python/{f=1;next}/^```/{f=0}f' docs/research/EVD-09.md | python3 - | diff - tests/e06/EVD-09.json
```

```python
import json, random
from fractions import Fraction as F

N, PERIODS, SEED = 40, 12, 20261222  # declared synthetic baseline, no real person or payment
rng = random.Random(SEED)
pay = [rng.randrange(3000, 9000, 50) * 10**6 for _ in range(N)]  # USDC atoms, 50 USDC steps

def amounts():  # one month in ten carries a one-off adjustment
    return [[a + (rng.randrange(1, 400) * 10**6 if rng.random() < 0.1 else 0) for a in pay]
            for _ in range(PERIODS)]

def link(keys):
    """Chance that an observer matches a payment to the same person's payment one period later.
    keys[p][i] is all the observer sees. Equal keys are guessed uniformly, no match is a blind guess."""
    hit = F(0)
    for p in range(PERIODS - 1):
        for i in range(N):
            same = [j for j in range(N) if keys[p + 1][j] == keys[p][i]]
            hit += F(1, N) if not same else F(int(i in same), len(same))
    return hit / (N * (PERIODS - 1))

def ranks(jitter, shuffle):  # payout order is all that is visible
    out = []
    for _ in range(PERIODS):
        order = list(range(N))
        if shuffle:
            rng.shuffle(order)
        t = [6 * order[i] + rng.randint(0, jitter) for i in range(N)]
        by_time = sorted(range(N), key=lambda i: (t[i], i))
        out.append([by_time.index(i) for i in range(N)])
    return out

am = amounts()
sweeps = [i if i % 2 == 0 else None for i in range(N)]  # half later pay into one fixed own address
results = {
    "stable address (the verified payee model)": link([list(range(N))] * PERIODS),
    "new address, exact amount visible": link(am),
    "new address, amount in 500 USDC bands": link([[a // (500 * 10**6) for a in m] for m in am]),
    "new address, amount hidden, fixed order, 2 s jitter": link(ranks(2, False)),
    "new address, amount hidden, fixed order, 60 s jitter": link(ranks(60, False)),
    "new address, amount hidden, random order": link(ranks(2, True)),
    "as above, half sweep to a fixed address": link([sweeps] * PERIODS),
    "nothing visible": link([[0] * N] * PERIODS),
}
# A reader who saw period 0 with names, then lost access, names later payments by amount alone.
def after_revocation(p):
    hit = F(0)
    for i in range(N):
        same = [j for j in range(N) if am[p][j] == am[0][i]]
        hit += F(1, N) if not same else F(int(i in same), len(same))
    return hit / N

blind = F(1, N)
bps = lambda f: int(f * 10000)
rows = [{"observer": k, "linkBps": bps(v), "persistentLinkage": v > 2 * blind} for k, v in results.items()]
review = False  # no independent privacy review exists
print(json.dumps({
    "case": "V-EVD-09", "synthetic": True, "liveProof": False,
    "baseline": {"employees": N, "periods": PERIODS, "seed": SEED, "blindGuessBps": bps(blind),
                 "persistentLinkageRule": "linkBps above twice the blind guess"},
    "linkage": rows,
    "revokedReader": [{"period": p, "namedByAmountBps": bps(after_revocation(p))} for p in (1, PERIODS - 1)],
    "independentReview": review,
    "privacyRelease": "GO" if review and not rows[0]["persistentLinkage"] else "NO_GO",
}, indent=1))
```

## Source

1. Stellar developer documentation, "Privacy on Stellar", https://developers.stellar.org/docs/build/apps/privacy, accessed 2026-12-22.

Local only, TRIAL pending, no live proof. Deferred: development stage, external verification pending.
