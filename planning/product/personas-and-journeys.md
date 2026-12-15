# Access and first outcome
Provision membership from a reviewed org manifest, verify signing identity and inspect roles before showing treasury data. All screens recheck tenant and contract authority.

| Persona | Role | First flow | Failure handling |
|---|---|---|---|
| P01 | ADMIN | Create treasury → link wallet → set and simulate limits → activate → approve independent proposal | Correct invalid cap, revoke or pause |
| P02 | OPERATOR | Observe deficit → quote → evaluate → request approval → reserve → dispatch → inspect receipt | Investigate unknown submission, never reburn |
| P03 | AUDITOR | Select org → compare timeline, fees and policy version → export snapshot | Report unexplained discrepancy without editing ledger |
| P04 | DEVELOPER | Read docs → discover enabled routes → use authenticated SDK → inspect outcome | Use fixture examples when no live permission |
| P05 | AGENT | Receive grant → compare target → propose → hand off to human | Stop on stale observation, revocation or absent quote |
| P06 | PUBLIC | Open demo → follow published proofs → reproduce clean-clone checks | Use labeled recording or unavailable state |
