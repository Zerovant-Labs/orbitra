"""Standalone specification validator reading only spec/ and config/."""
from __future__ import annotations

import base64
import binascii
from collections import Counter
import json
from pathlib import Path
import re
import sys

from jsonschema import Draft202012Validator as Validator, FormatChecker
from openapi_spec_validator import validate as validate_openapi
import yaml

ROOT = Path(__file__).resolve().parent.parent
SPEC = ROOT / "spec"


class UniqueYamlLoader(yaml.SafeLoader):
    def construct_mapping(self, node, deep=False):
        keys = [self.construct_object(k, deep=deep) for k, _ in node.value]
        assert len(set(keys)) == len(keys), ("duplicate YAML key", node.start_mark)
        return super().construct_mapping(node, deep=deep)


def unique_json(pairs):
    out = {}
    for k, v in pairs:
        assert k not in out, f"Duplicate JSON key: {k!r}"
        out[k] = v
    return out


def load_yaml(path: Path):
    return yaml.load(path.read_text(encoding="utf-8"), Loader=UniqueYamlLoader)


def load_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_json)


def keyed(items, field="id"):
    by = {x[field]: x for x in items}
    assert len(by) == len(items), ("duplicate key", field)
    return by


def main() -> int:
    expected_top = {
        "contract-events.yaml",
        "domain-types.yaml",
        "errors.yaml",
        "openapi.yaml",
        "route-matrix.yaml",
        "transitions.yaml",
    }
    actual_top = {
        p.name for p in SPEC.iterdir() if p.is_file() and p.suffix in {".json", ".yaml", ".yml"}
    }
    assert actual_top == expected_top, (
        f"Unexpected or missing spec top-level files: {actual_top ^ expected_top}"
    )

    api = load_yaml(SPEC / "openapi.yaml")
    assert isinstance(api, dict), "spec/openapi.yaml must be a mapping"
    validate_openapi(api)
    schemas = api["components"]["schemas"]

    def verify_oas(schema_name: str, value):
        Validator(
            {"components": api["components"], "$ref": f"#/components/schemas/{schema_name}"},
            format_checker=FormatChecker(),
        ).validate(value)

    domain = load_yaml(SPEC / "domain-types.yaml")
    assert domain["scalars"].items() <= schemas.items()
    for name, fields in domain["fields"].items():
        decl = schemas[name]
        assert list(fields) == decl["required"], (name, list(fields), decl["required"])
        for field, value_type in fields.items():
            prop = decl["properties"][field]
            assert prop.get("items", prop)["$ref"].split("/")[-1] == value_type.lstrip("*"), (
                name,
                field,
            )

    examples = load_json(SPEC / "fixtures" / "http.json")
    ops = {}
    for path, verbs in api["paths"].items():
        for verb, op in verbs.items():
            oid = op["operationId"]
            assert oid not in ops, f"Duplicate operationId: {oid}"
            ops[oid] = op
            assert examples[oid]["method"] == verb.upper(), (oid, verb)
            assert sorted(re.findall(r"{(\w+)}", path)) == sorted(
                p["name"] for p in op["parameters"] if p["in"] == "path"
            ), (oid, path)
            for media in list(op["responses"].values()) + (
                [op["requestBody"]] if "requestBody" in op else []
            ):
                content = media["content"]["application/json"]
                verify_oas(content["schema"]["$ref"].split("/")[-1], content["example"])
            ex = examples[oid]
            assert ex["response"] == op["responses"][str(ex["status"])]["content"]["application/json"]["example"], oid
            if "requestBody" in op:
                assert ex["body"] == op["requestBody"]["content"]["application/json"]["example"], oid

    assert set(examples) == set(ops), (set(examples) ^ set(ops))

    fsm = keyed(load_yaml(SPEC / "transitions.yaml"))
    transition_schema_path = SPEC / "event-schemas" / "transition.schema.json"
    event_schema = load_json(transition_schema_path)
    Validator.check_schema(event_schema)
    example_event = examples["timeline"]["response"]["items"][0]
    for t in fsm.values():
        for prev in t["prior"]:
            item = dict(example_event, machine=t["machine"], type=t["event"], prior=prev, next=t["next"])
            Validator(event_schema, format_checker=FormatChecker()).validate(item)
            assert not Validator(event_schema, format_checker=FormatChecker()).is_valid(
                dict(item, next="INVENTED")
            )
        assert t["terminal"] == (
            not any(x["machine"] == t["machine"] and t["next"] in x["prior"] for x in fsm.values())
        ), t["id"]

    fixture_files = sorted(p for p in (SPEC / "fixtures").glob("*.json") if p.name != "http.json")
    assert fixture_files, "Expected intent fixtures in spec/fixtures/"
    for f in fixture_files:
        rec = load_json(f)
        assert rec["fixture"] and rec["intent"]["status"] == rec["milestones"][-1], f.name
        verify_oas("Intent", rec["intent"])
        if int(rec["actualCredit"]):
            assert int(rec["sourceGross"]) == 10 * (int(rec["actualFee"]) + int(rec["actualCredit"])), f.name
        assert int(rec["claimRemaining"]) <= int(rec["actualCredit"]), f.name

    route_matrix_path = SPEC / "route-matrix.yaml"
    routes = keyed(load_yaml(route_matrix_path), "route_id")
    assert list(routes) == schemas["RouteId"]["enum"], (list(routes), schemas["RouteId"]["enum"])
    strkeys = set(re.findall(r"\b[GC][A-Z2-7]{55}\b", route_matrix_path.read_text(encoding="utf-8")))
    for addr in strkeys:
        raw = base64.b32decode(addr)
        assert raw[0] == {"G": 48, "C": 16}[addr[0]] and binascii.crc_hqx(raw[:-2], 0) == int.from_bytes(
            raw[-2:], "little"
        ), addr

    testnet_schema = load_json(ROOT / "config" / "testnet.schema.json")
    assert testnet_schema.get("$schema") == "https://json-schema.org/draft/2020-12/schema"
    Validator.check_schema(testnet_schema)

    for aux in ("contract-events.yaml", "errors.yaml"):
        doc = load_yaml(SPEC / aux)
        assert doc, f"Empty {aux}"

    validated = {
        SPEC / "openapi.yaml",
        SPEC / "domain-types.yaml",
        SPEC / "transitions.yaml",
        SPEC / "route-matrix.yaml",
        SPEC / "contract-events.yaml",
        SPEC / "errors.yaml",
        transition_schema_path,
        SPEC / "fixtures" / "http.json",
        *fixture_files,
    }
    all_spec_data = {
        p for p in SPEC.rglob("*") if p.is_file() and p.suffix in {".json", ".yaml", ".yml"}
    }
    orphans = sorted(str(p.relative_to(ROOT)) for p in (all_spec_data - validated))
    assert not orphans, f"Orphan spec files: {orphans}"

    tier_counts = dict(Counter(op["x-tier"] for op in ops.values()))
    print(
        f"Spec validation passed: ops={tier_counts} transitions={len(fsm)} "
        f"intent_fixtures={len(fixture_files)} routes={len(routes)} strkeys={len(strkeys)}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
