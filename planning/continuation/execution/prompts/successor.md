# Worker recovery

Read planning/continuation/START_HERE.md, AGENTS.md, the relevant brief rows and D-060–069. Verify owner release, control epoch, lease generation, accepted dependency SHAs, plan and runtime spec digests before editing. Refuse stale or overlapping authority. One claimed packet at a time, one isolated checkout. Read only its graph row, packet, affected references, controls, cases and last checkpoint. No live actions, signing, publishing or unrequested credentials. Record proof and the exact next action at every milestone. Stop affected work on ambiguity.

Fetch the authorized control ref and the previous generation without overwriting either. Fence the old generation through L0. Compare the last acknowledged commit to the accepted base and approved paths. Rerun its reported test before edits. Investigate outstanding transactions with the operator. Follow the named next action on work/<task>/g<new generation>. If no verified checkpoint exists restart at the accepted base and explicitly record unpushed loss. A late worker stops and submits only a review diff.

## Checkpoint format

Append to planning/continuation/execution/checkpoints/<task>/g<generation>.md. One section per UTC instant. Include epoch, generation, actor, lease expiry, accepted base, reviewed dependency SHAs, spec digest, actual changed paths, product SHA, completed steps, commands and observed outputs, exact failure reproduction, evidence locations, unresolved blockers, next action, pending external effects, authorized published ref and unpushed work. No keys or raw customer data. Commit product first, checkpoint second. L0 records observed checkpoint SHA separately. A separate clone must fetch it before remote durability is claimed.

Example only, F02 g1 — local synthetic eligibility assertion failed at 86400. No contract invocation. Reproduce with python3 planning/continuation/verification/rehearse.py. Next compare 86399 vs 86400 and capacity rejection with F02 vectors, then lock g2. See recorded synthetic hashes in verification/rehearsal.json.
