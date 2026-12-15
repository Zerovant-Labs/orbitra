"""Classify a complete Git diff using the trusted base revision's CI policy."""
import argparse
from fnmatch import fnmatchcase
import json
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parent.parent


def matches(path, patterns):
    return any(fnmatchcase(path, pattern) for pattern in patterns)


def classify(paths, policy, elevate=False):
    highest = 0
    jobs = set()
    unknown = []
    owners = policy["owners"]
    for path in paths:
        if not elevate and matches(path, policy["C0"]):
            continue
        if not elevate and matches(path, policy["C1"]):
            highest = max(highest, 1)
            continue
        highest = 2
        if not matches(path, policy["C2"]):
            if elevate and matches(path, policy["C0"] + policy["C1"]):
                jobs.add("critical-web-docs" if path.startswith(("docs/", "apps/")) else "critical-agent-sdk")
            else:
                unknown.append(path)
            continue
        if matches(path, ["scripts/classify.py", "scripts/test-classifier.sh", "tests/lead/**", "config/ci-risk.json", ".github/**"]):
            jobs.add("critical-ci")
        elif matches(path, ["spec/**", "planning/**", "packages/generated-types/**"]):
            jobs.add("critical-spec")
            if path.startswith(("spec/", "packages/generated-types/")):
                jobs.update(policy["jobs"].values())
        elif path.startswith("crates/rail-common/"):
            jobs.update(policy["jobs"].values())
        elif matches(path, policy["shared"]):
            jobs.add("critical-release")
            if path.startswith(("Cargo", "pnpm", "rust-toolchain", "foundry", "package", "tsconfig")):
                jobs.update(policy["jobs"].values())
        else:
            for owner, patterns in owners.items():
                if matches(path, patterns):
                    jobs.add(policy["jobs"][owner])
                    if not path.startswith(("tests/", "evidence/")):
                        jobs.update(policy["impacted"][owner])
    if highest == 2 and not jobs and not unknown:
        unknown.append("critical change has no mapped suite")
    return {"risk": f"C{highest}", "jobs": sorted(jobs), "unknown": unknown}


def changed(base, head):
    ancestor = subprocess.check_output(["git", "merge-base", base, head], text=True).strip()
    raw = subprocess.check_output(["git", "diff", "--no-ext-diff", "--name-status", "-z", "--find-renames", ancestor, head])
    entries = iter(raw.decode().split("\0")[:-1])
    paths = set()
    for status in entries:
        path = next(entries)
        paths.add(path)
        if status.startswith(("R", "C")):
            paths.add(next(entries))
    return sorted(paths)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--base", required=True)
    parser.add_argument("--head", required=True)
    parser.add_argument("--merge")
    parser.add_argument("--critical", action="store_true")
    args = parser.parse_args()
    paths = changed(args.base, args.head)
    if args.merge:
        paths = sorted(set(paths) | set(changed(args.base, args.merge)))
    policy = json.loads((ROOT / "config/ci-risk.json").read_text())
    print(json.dumps(classify(paths, policy, args.critical), separators=(",", ":")))


if __name__ == "__main__":
    main()
