# LIQ-08 bilateral FX with signed quotes

Local model (tests/e02/LIQ-08.json): each leg checked against signed minimum output and expiry. Both-in-bounds passes; below-minimum and expired legs reject. Legs sit in separate failure domains (different chains), so leg 1 can commit while leg 2 fails.

Verdict: **NO-GO for any atomicity claim**. Supportable claim: per-leg minimum output and expiry only. Local only, no live proof.
