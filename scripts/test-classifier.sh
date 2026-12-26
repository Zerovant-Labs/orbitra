#!/usr/bin/env bash
set -euo pipefail
(set -o igncr) 2>/dev/null && set -o igncr || true

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]:-$0}")" && pwd -P)"
cd "$SCRIPT_DIR/.."

bash scripts/python.sh - <<'PY'
import json
from pathlib import Path
import sys

sys.path.insert(0, "scripts")
from classify import classify

policy = json.loads(Path("config/ci-risk.json").read_text(encoding="utf-8"))
cases = json.loads(Path("tests/lead/risk.json").read_text(encoding="utf-8"))
assert len(cases) >= 9, f"expected at least 9 risk cases, got {len(cases)}"

for case in cases:
    observed = classify(case["files"], policy, case["semantic"] == "CRITICAL")
    jobs = set(observed["jobs"])
    if observed["unknown"]:
        jobs.add("BLOCK_UNMAPPED")
    assert observed["risk"] == case["expected"], (case["case"], observed)
    assert set(case["jobs"]) <= jobs and bool(jobs) == bool(case["jobs"]), (
        case["case"],
        observed,
    )
    print(case["case"], observed["risk"], ",".join(sorted(jobs)) or "NOT_REQUIRED")

for name in ("review.yml", "gates.yml"):
    source = Path(".github/workflows", name).read_text(encoding="utf-8")
    assert "\n  push:" not in source and "\n  pull_request_target:" not in source, name

assert "tallyrail-accept" in Path(".github/workflows/review.yml").read_text(encoding="utf-8")
print(f"Classifier verification passed: {len(cases)}/{len(cases)} cases")
PY
