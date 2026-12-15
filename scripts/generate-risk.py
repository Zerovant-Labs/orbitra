"""Mirror the reviewed YAML policy for dependency-free PR classification."""
import json
from pathlib import Path

import yaml


def read(path):
    return yaml.safe_load(Path(path).read_text())


source = read("planning/verification/ci-critical-paths.yaml")
ownership = read("planning/architecture/ownership.yaml")
jobs = source["jobs"]
impacted = {}
for owner in jobs:
    dependents = set()
    frontier = [owner]
    while frontier:
        dependency = frontier.pop()
        for consumer, job in jobs.items():
            if dependency in job.get("imports", []) and consumer not in dependents:
                dependents.add(consumer)
                frontier.append(consumer)
    impacted[owner] = sorted(jobs[worker]["name"] for worker in dependents)
record = {
    "C0": source["C0"],
    "C1": source["C1"],
    "C2": source["C2"],
    "jobs": {worker: job["name"] for worker, job in jobs.items()},
    "impacted": impacted,
    "shared": ownership["sharedReadOnly"],
    "owners": ownership["domains"],
}
Path("config/ci-risk.json").write_text(json.dumps(record, indent=2) + "\n")
fixtures = read("planning/verification/classifier-cases.yaml")
Path("tests/lead/risk.json").write_text(json.dumps(fixtures, indent=2) + "\n")
