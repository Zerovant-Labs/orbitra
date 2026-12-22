# EVD-10 recipient-bound expiring eligibility proofs

Prototype (synthetic, local, python sha256 merkle; not a contract): root R over eligible recipients, claim = (recipient, proof, claim_id), nullifier = H(R, recipient, claim_id), expiry exclusive.

Results (tests/e02/EVD-10.json): valid claim accepted; reuse, recipient substitution, expiry, unapproved root and non-member proof each rejected with a distinct reason; all 6 prototype checks pass.

Trust assumptions: an approver signs/publishes R; claimants trust R includes them; the verifier must be told which roots are approved.

Verdict: **NO-GO**. Censorship ambiguity (omitted leaf is indistinguishable from ineligible) and no independent review available. Revisit when a published-leaf-set audit and reviewer exist. Local only, no live proof.
