# LIQ-07 opt-in multilateral netting

Local reproduction (tests/e02/LIQ-07.json): 5 synthetic signed obligations (A->B 100, B->C 70, C->A 30 USDC; A<->C 5 EURC each way). Gross USDC 200 nets to A -70, B +30, C +40; EURC nets to 0 for both; residual per asset is 0 (conserved). Signatures are synthetic hash tags, not cryptographic evidence.

Default handling: if B defaults, unmet net is not covered by anything in the spec; pro-rata, last-in and insurance-fund rules give different outcomes.

Verdict: **NO-GO** until default loss allocation and opt-in consent records are specified. Local only, no live proof.
