"""Mirror the reviewed YAML policy for dependency-free PR classification."""
import json
from pathlib import Path
import sys

try:
    import yaml
except ImportError:
    yaml = None


def read_yaml(path: Path):
    if yaml is None:
        raise RuntimeError("PyYAML is required to regenerate from planning YAML")
    return yaml.safe_load(path.read_text(encoding="utf-8"))


def main() -> int:
    ci_paths = Path("spec/ci-critical-paths.yaml")
    ownership_path = Path("spec/ownership.yaml")
    cases_path = Path("spec/classifier-cases.yaml")

    # Fallback when standalone canonical artifacts config/ci-risk.json + tests/lead/risk.json are already frozen.
    if not (ci_paths.is_file() and ownership_path.is_file() and cases_path.is_file()):
        risk_cfg = json.loads(Path("config/ci-risk.json").read_text(encoding="utf-8"))
        risk_cases = json.loads(Path("tests/lead/risk.json").read_text(encoding="utf-8"))
        assert risk_cfg.get("jobs") and risk_cfg.get("owners") and isinstance(risk_cases, list)
        print(
            f"Verified standalone CI risk policy ({len(risk_cfg['jobs'])} jobs, {len(risk_cases)} classifier cases)."
        )
        return 0

    source = read_yaml(ci_paths)
    ownership = read_yaml(ownership_path)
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
    Path("config/ci-risk.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    fixtures = read_yaml(cases_path)
    Path("tests/lead/risk.json").write_text(json.dumps(fixtures, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
