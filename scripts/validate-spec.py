"""Standalone specification validator reading only spec/ and config/."""
from __future__ import annotations

import base64
import binascii
import hashlib
from collections import Counter
import json
from pathlib import Path
import re
import subprocess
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


# --- ORBITRA/INTENT/2 reference serializer (interfaces.md "Commitment and provider contracts") ---
def _u(n: int, width: int) -> bytes:
    return int(n).to_bytes(width, "big")


def _i128(n) -> bytes:
    return int(n).to_bytes(16, "big", signed=True)


def _str(x: str) -> bytes:
    b = x.encode("utf-8")
    return _u(len(b), 4) + b


def _b32(h: str, raw: bytes | None = None) -> bytes:
    out = raw if raw is not None else bytes.fromhex(h[2:] if h.startswith("0x") else h)
    assert len(out) == 32, h
    return out


def intent_v1_body(i: dict) -> bytes:
    """Existing v1 field order from crates/domain/src/intent.rs, without the v1 domain."""
    return b"".join(
        [
            _b32(i["epoch"]),
            bytes.fromhex(i["org"].replace("-", "")),
            _str(i["treasury"]),
            _b32(i["networkHash"]),
            _u(i["version"], 4),
            _b32(i["policyHash"]),
            _str(i["proposer"]),
            _b32(i["grantId"]),
            _u(i["route"], 4),
            _u(i["chainId"], 8),
            _str(i["sourceAsset"]),
            _str(i["destinationAsset"]),
            _i128(i["gross"]),
            bytes.fromhex(i["beneficiary"][2:]),
            _u(i["action"], 4),
            bytes.fromhex(i["handler"][2:]),
            _i128(i["minimum"]),
            _i128(i["feeCap"]),
            _i128(i["nativeCap"]),
            _b32(i["quoteHash"]),
            _b32(i["nonce"]),
            _u(i["deadline"], 8),
        ]
    )


def typed_beneficiary(raw: bytes) -> bytes:
    """D-070: typed beneficiary = u8 kind + raw payload. 0x01 EVM 20 bytes, 0x02 Stellar 32 bytes; else reject."""
    want = {1: 20, 2: 32}
    assert raw and raw[0] in want and len(raw) == 1 + want[raw[0]], "invalid typed beneficiary"
    return raw


def legs_digest(legs: list) -> str:
    out = b"ORBITRA/LEGS/1\0" + _u(len(legs), 1)
    for leg in legs:
        beneficiary = typed_beneficiary(bytes.fromhex(leg["beneficiary"][2:]))
        out += (
            _u(leg["position"], 1)
            + _b32(leg["payeeVersionDigest"])
            + _str(leg["network"])
            + _u(len(beneficiary), 4)
            + beneficiary
            + _u({"fixed": 1, "bps": 2}[leg["allocationKind"]], 1)
            + _i128(leg["value"])
            + _i128(leg["minimum"])
            + _u(leg["action"], 4)
            + _b32(leg["adapterVersionHash"])
        )
    return "0x" + hashlib.sha256(out).hexdigest()


def intent_v2_preimage(i: dict) -> bytes:
    return b"".join(
        [
            b"ORBITRA/INTENT/2\0",
            intent_v1_body(i),
            _u(i["policyAuthorityEpoch"], 8),
            _u(i["routeConfigRevision"], 8),
            _u(i["sourceScale"], 1),
            _u(i["destScale"], 1),
            _b32(i["vaultIdentity"]),
            _b32(i["adapterCodeHash"]),
            _b32(i["ruleSnapshot"]),
            _b32(i["obligationCommitment"]),
            _b32(i["payeeVersionDigest"]),
            _u(i["quoteValidUntil"], 8),
            _u(i["maxQuoteAge"], 8),
            _i128(i["providerFeeCeiling"]),
            _i128(i["requestedSponsorFee"]),
            _i128(i["sponsorCeiling"]),
            _u(i["sponsorBps"], 2),
            _u(i["totalFeeBps"], 2),
            _b32(i["feePayerCommitment"]),
            _b32(legs_digest(i["legs"])),
        ]
    )


def digest_v2(i: dict) -> str:
    return "0x" + hashlib.sha256(intent_v2_preimage(i)).hexdigest()


def digest_v1(i: dict) -> str:
    return "0x" + hashlib.sha256(b"ORBITRA/INTENT/1\0" + intent_v1_body(i)).hexdigest()


def deny_reason(i: dict, ctx: dict):
    """Mechanical pre-dispatch denial for a v2 vector; None when the vector is acceptable."""
    if int(i["gross"]) < int(i["minimum"]) + int(i["providerFeeCeiling"]) + int(i["requestedSponsorFee"]):
        return "INVALID_AMOUNT"
    if i["destScale"] != ctx["assetDestScale"]:
        return "AMOUNT_UNREPRESENTABLE"
    if i["deadline"] <= ctx["now"]:
        return "STALE_QUOTE"
    if [leg["position"] for leg in i["legs"]] != list(range(len(i["legs"]))):
        return "INVALID_REQUEST"
    if i["networkHash"] != ctx["expectedNetworkHash"]:
        return "INVALID_REQUEST"
    return None


def check_intent_v2_golden(path: Path, error_codes: set) -> int:
    rec = load_json(path)
    ctx = rec["context"]
    by_id = keyed(rec["cases"])
    for case in rec["cases"]:
        i = case["intent"]
        assert intent_v2_preimage(i).hex() == case["preimageHex"], case["id"]
        assert digest_v2(i) == case["digest"], case["id"]
        assert deny_reason(i, ctx) == case["denyReason"], case["id"]
        assert case["denyReason"] is None or case["denyReason"] in error_codes, case["id"]
        if case.get("mutatesFrom"):  # a changed bound field must void signatures on the base digest
            assert case["digest"] != by_id[case["mutatesFrom"]]["digest"], case["id"]
        if "v1Digest" in case:
            assert digest_v1(i) == case["v1Digest"] and case["v1Digest"] != case["digest"], case["id"]
    for bad in rec["invalidTypedBeneficiaries"]:  # D-070 negatives must be rejected by the serializer
        try:
            typed_beneficiary(bytes.fromhex(bad["hex"][2:]))
        except AssertionError:
            continue
        raise AssertionError("accepted invalid typed beneficiary " + bad["id"])
    required = {
        "human-grant-zero", "delegated-grant", "insufficient-gross", "altered-leg-order",
        "network-swap", "expired", "wrong-decimal-scale", "legacy-v1-success",
    }
    assert required <= set(by_id), required - set(by_id)
    assert by_id["human-grant-zero"]["intent"]["grantId"] == "0x" + "00" * 32
    assert by_id["delegated-grant"]["intent"]["grantId"] != "0x" + "00" * 32
    return len(rec["cases"])


def check_split_5_4(path: Path) -> None:
    rec = load_json(path)
    gross, provider, sponsor = (int(rec[k]) for k in ("gross", "providerFee", "sponsorFee"))
    net = gross - provider - sponsor
    assert net == int(rec["net"]), "net"
    assert [leg["position"] for leg in rec["legs"]] == list(range(len(rec["legs"])))
    assert sum(leg["bps"] for leg in rec["legs"]) == 10000
    assert sum(int(leg["amount"]) for leg in rec["legs"]) == net
    for leg in rec["legs"]:
        assert int(leg["amount"]) == net * leg["bps"] // 10000, leg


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

    def verify_oas(schema, value):
        # schema: a component name, or an inline schema object (may itself be a $ref)
        if isinstance(schema, str):
            schema = {"$ref": f"#/components/schemas/{schema}"}
        Validator({"components": api["components"], **schema}, format_checker=FormatChecker()).validate(value)

    domain = load_yaml(SPEC / "domain-types.yaml")
    assert domain["scalars"].items() <= schemas.items()
    for name, fields in domain["fields"].items():
        decl = schemas[name]
        assert [f for f in fields if not f.endswith("?")] == decl["required"], (name, list(fields), decl["required"])
        for field, value_type in ((f.rstrip("?"), t) for f, t in fields.items()):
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
                assert media["content"], oid
                for mime, content in media["content"].items():
                    if mime == "application/json":
                        verify_oas(content["schema"], content["example"])
                    else:  # non-JSON bodies (text/plain, application/pdf) carry a string example
                        assert isinstance(content["example"], str), (oid, mime)
            ex = examples[oid]
            resp_content = op["responses"][str(ex["status"])]["content"]
            assert ex["response"] == (resp_content.get("application/json") or next(iter(resp_content.values())))["example"], oid
            if "requestBody" in op:
                assert ex["body"] == next(iter(op["requestBody"]["content"].values()))["example"], oid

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

    fixture_files = sorted(
        p for p in (SPEC / "fixtures").glob("*.json") if p.name not in {"http.json", "split-5_4.json"}
    )
    assert fixture_files, "Expected intent fixtures in spec/fixtures/"
    for f in fixture_files:
        rec = load_json(f)
        assert rec["fixture"] and rec["intent"]["status"] == rec["milestones"][-1], f.name
        verify_oas("Intent", rec["intent"])
        if int(rec["actualCredit"]):
            assert int(rec["sourceGross"]) == 10 * (int(rec["actualFee"]) + int(rec["actualCredit"])), f.name
        assert int(rec["claimRemaining"]) <= int(rec["actualCredit"]), f.name

    golden_path = SPEC / "fixtures" / "intent-v2" / "golden.json"
    split_path = SPEC / "fixtures" / "split-5_4.json"
    golden_cases = check_intent_v2_golden(golden_path, set(schemas["ErrorCode"]["enum"]))
    check_split_5_4(split_path)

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

    # Receipt fixtures must match the schema and be backed by the raw captures.
    public = SPEC / "fixtures" / "public-settlement"
    for receipt in public.glob("*.json"):
        verify_oas("PublicSettlement", load_json(receipt))
    subprocess.run([sys.executable, "-I", str(public / "check.py")], check=True)

    validated = {
        *public.rglob("*.json"),
        SPEC / "openapi.yaml",
        SPEC / "domain-types.yaml",
        SPEC / "transitions.yaml",
        SPEC / "route-matrix.yaml",
        SPEC / "contract-events.yaml",
        SPEC / "errors.yaml",
        transition_schema_path,
        SPEC / "fixtures" / "http.json",
        golden_path,
        split_path,
        *fixture_files,
    }
    all_spec_data = {
        p for p in SPEC.rglob("*") if p.is_file() and p.suffix in {".json", ".yaml", ".yml"}
    }
    orphans = sorted(str(p.relative_to(ROOT)) for p in (all_spec_data - validated))
    assert not orphans, f"Orphan spec files: {orphans}"

    tier_counts = dict(Counter(op["x-tier"] for op in ops.values()))
    # Lockstep with the R4 inventory: 62 baseline H + 134 additions, D-079(c), public settlement; 3 P, 56 transitions.
    assert tier_counts == {"H": 198, "P": 3}, tier_counts
    assert len(fsm) == 56, len(fsm)
    print(
        f"Spec validation passed: ops={tier_counts} transitions={len(fsm)} "
        f"intent_fixtures={len(fixture_files)} golden_v2={golden_cases} routes={len(routes)} strkeys={len(strkeys)}"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
