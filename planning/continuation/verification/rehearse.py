"""Disposable local handoff exercise. Only synthetic files and local Git paths."""
import json
import subprocess
import sys
import tempfile
import time
from pathlib import Path

if not __debug__:
    raise RuntimeError("Run without optimization")

def git(where, *args):
    return subprocess.check_output(
        ["git", "-c", "user.name=Orbitra Drill", "-c", "user.email=drill@example.invalid",
         "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", *args],
        cwd=where, stderr=subprocess.STDOUT, text=True).strip()

def record(repo, name, data):
    (repo / name).write_text(data)
    git(repo, "add", "--", name)
    git(repo, "commit", "-qm", name)
    return git(repo, "rev-parse", "HEAD")

def test(repo):
    return subprocess.run([sys.executable, "-c", (repo / "test").read_text()],
                          cwd=repo, capture_output=True).returncode

with tempfile.TemporaryDirectory(prefix="orbitra-rehearsal-") as tmp:
    base = Path(tmp)
    lead, first, second, web, replacement = [base / n for n in ("coord", "first", "second", "web", "review")]
    lead.mkdir()
    git(lead, "init", "-q", "-b", "integration/r4")
    record(lead, "test", "from pathlib import Path\nassert Path('fixture').read_text()=='86399:held 86400:eligible'")
    origin = record(lead, "fixture", "86399:held 86400:held")
    git(lead, "switch", "-qc", "control/orbitra-next")
    record(lead, "ledger", json.dumps(dict(epoch=1, task="F02", gen=1, origin=origin)))
    git(base, "clone", "-q", "--no-local", str(lead), str(first))
    git(first, "switch", "-qc", "work/F02/g1", origin)
    assert test(first) == 1
    head = record(first, "checkpoint", "F02 g1 synthetic only. No effects. Run test. Correct second boundary.")
    git(lead, "fetch", str(first), "work/F02/g1:refs/heads/work/F02/g1")
    start = time.monotonic()
    record(lead, "ledger", json.dumps(dict(epoch=1, task="F02", gen=2, origin=origin, resume=head, fenced=[1])))
    git(base, "clone", "-q", "--no-local", str(lead), str(second))
    lease = json.loads((second / "ledger").read_text())
    git(second, "switch", "-qc", "work/F02/g2", lease["resume"])
    assert "No effects" in (second / "checkpoint").read_text() and test(second) == 1
    elapsed = time.monotonic()-start
    good = record(second, "fixture", "86399:held 86400:eligible")
    assert test(second) == 0
    git(lead, "fetch", str(second), "work/F02/g2:refs/heads/work/F02/g2")
    stale = record(first, "fixture", "late")
    git(lead, "fetch", str(first), "work/F02/g1:refs/heads/work/F02/g1")
    git(base, "clone", "-q", "--no-local", str(lead), str(replacement))
    state = json.loads((replacement / "ledger").read_text())
    assert state["fenced"] == [1] and state["resume"] == head
    def permitted(gen, sha):
        return gen == state["gen"] and sha == git(replacement, "rev-parse", f"origin/work/F02/g{gen}")
    assert not permitted(1, stale) and permitted(2, good)
    git(replacement, "switch", "-qc", "reviewed", good)
    assert test(replacement) == 0
    git(lead, "switch", "-q", "integration/r4")
    git(lead, "merge", "--ff-only", good)
    assert git(lead, "rev-parse", "HEAD") == good and test(lead) == 0
    git(base, "clone", "-q", "--no-local", str(lead), str(web))
    git(web, "switch", "-qc", "work/F08/g1")
    assert test(web) == 0
    record(web, "display", "Eligible at 86400")
    git(replacement, "switch", "-q", "control/orbitra-next")
    git(replacement, "fetch", "origin")
    state["accepted"] = git(replacement, "rev-parse", "origin/integration/r4")
    assert state["accepted"] == good
    state["epoch"] += 1
    record(replacement, "ledger", json.dumps(state))
    print(json.dumps(dict(scope="synthetic local clones only", secondsToReproduce=round(elapsed,3),
        baseline=origin, checkpoint=head, reviewed=good, staleRejected=stale,
        coordinatorEpoch=state["epoch"], resumed="F08", missingContext=[], lostCommittedChanges=0,
        limitations="No network, human independence, actual contract test or remote enforcement proved."), indent=2))
