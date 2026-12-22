"""Generate the Rust wire DTOs from the frozen domain records."""
import json
from pathlib import Path
import re
import sys

import yaml


def rust_variant(value):
    parts = re.findall(r"[A-Za-z0-9]+", value)
    result = "".join(part[0].upper() + part[1:].lower() for part in parts)
    return "Value" + result if result[0].isdigit() else result


def rust_field(name):
    result = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", name).lower()
    return "r#" + result if result in {"type", "match", "ref", "move", "use"} else result


definitions = yaml.safe_load(Path("spec/domain-types.yaml").read_text())
lines = ["// Generated from spec/domain-types.yaml by scripts/generate.sh.",
         "use serde::{Deserialize, Serialize};", ""]
for name, shape in definitions["scalars"].items():
    if "enum" in shape:
        lines += ["#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]",
                  f"pub enum {name} {{"]
        variants = set()
        for value in shape["enum"]:
            variant = rust_variant(value)
            if variant in variants:
                raise ValueError(f"Duplicate generated enum variant: {name}.{variant}")
            variants.add(variant)
            lines += [f"    #[serde(rename = {json.dumps(value)})]", f"    {variant},"]
        lines += ["}", ""]
    else:
        rust_type = {"string": "String", "integer": "u32", "boolean": "bool"}[shape["type"]]
        lines += [f"pub type {name} = {rust_type};", ""]

for name, fields in definitions["fields"].items():
    lines += ["#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]",
              "#[serde(deny_unknown_fields)]", f"pub struct {name} {{"]
    for field, value_type in fields.items():
        optional = field.endswith("?")  # additive field: absent on the wire when None
        field = field.rstrip("?")
        rust_name = rust_field(field)
        member = f"Vec<{value_type[1:]}>" if value_type.startswith("*") else value_type
        if optional:
            member = f"Option<{member}>"
            lines.append('    #[serde(default, skip_serializing_if = "Option::is_none")]')
        if rust_name != field:
            lines.append(f"    #[serde(rename = {json.dumps(field)})]")
        lines.append(f"    pub {rust_name}: {member},")
    lines += ["}", ""]

Path(sys.argv[1]).write_text("\n".join(lines), encoding="utf-8", newline="\n")
