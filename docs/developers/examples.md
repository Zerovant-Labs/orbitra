# Developer Examples

Practical workflows covering authentication, intent creation, polling, recovery, and redacted exports.

## 1. Authenticate via Challenge and Verify

```bash
curl -s -X POST "$ORBITRA_URL/api/v1/auth/challenge" \
  -H "Content-Type: application/json" \
  -d '{"address":"G..."}'

curl -s -X POST "$ORBITRA_URL/api/v1/auth/verify" \
  -H "Content-Type: application/json" \
  -d '{"address":"G...","signature":"..."}'
```

## 2. Submit a CCTP Transfer and Poll (`@orbitra/sdk`)

Stellar CCTP amounts must satisfy `gross % 10 == 0` (no sub-micro dust):

```ts
const intent = await client.createIntent(
  {
    routeId: "cctp-stellar-sepolia-usdc-v1",
    amount: "250.5000000",
    recipient: "0x1111111111111111111111111111111111111111"
  },
  { idempotencyKey: crypto.randomUUID() }
);

// Polls at 5s initial interval, backing off to 30s, max 1800s total wait
const result = await client.pollIntent(intent.id);
```

## 3. Recover a Stalled Intent

```bash
# Immediate beneficiary retry (available anytime before reclaim or settlement)
curl -s -X POST "$ORBITRA_URL/api/v1/intents/$INTENT_ID/retry" \
  -H "Authorization: Bearer $TOKEN" \
  -H "Idempotency-Key: retry-$INTENT_ID-01"

# Sender reclaim (allowed only after 86400s timelock; mutually exclusive with retry/settlement)
curl -s -X POST "$ORBITRA_URL/api/v1/intents/$INTENT_ID/reclaim" \
  -H "Authorization: Bearer $TOKEN" \
  -H "Idempotency-Key: reclaim-$INTENT_ID-01"
```

## 4. Export Redacted JSONL Records

```bash
curl -s "$ORBITRA_URL/api/v1/exports?format=jsonl&limit=100" \
  -H "Authorization: Bearer $TOKEN" > ledger.jsonl
```
