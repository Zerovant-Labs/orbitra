"""Validate the planning overlay and an isolated copy of the original R2.1 seal."""
import collections
import hashlib
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import yaml
from openapi_spec_validator import validate

if not __debug__:
    raise RuntimeError("Validation requires assertions")
P = Path(__file__).resolve().parent
root = P.parents[1]
class Strict(yaml.SafeLoader):
    def construct_mapping(self, node, deep=False):
        result = super().construct_mapping(node, deep)
        assert len(result) == len(node.value), ("duplicate key", node.start_mark)
        return result

def load(path):
    return yaml.load((P / path).read_text(), Loader=Strict)

def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()

def sealed(base, manifest):
    names = set()
    for line in manifest.read_text().splitlines():
        digest, name = re.split(" [ *]", line, maxsplit=1)
        assert name not in names and sha(base / name) == digest, name
        names.add(name)
    return names

historical = sealed(root, root / "planning/SHA256SUMS")
assert {p.relative_to(root).as_posix() for p in (root/"planning").rglob("*")
        if p.is_file() and P not in p.parents and p.name != "SHA256SUMS"} | {"AGENTS.md"} == historical
with tempfile.TemporaryDirectory() as t:
    folder = Path(t)
    for name in historical | {"planning/SHA256SUMS"}:
        (folder/name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(root/name, folder/name)
    subprocess.run([sys.executable, "planning/validate.py"], cwd=t, check=True)
sealed(root, root/"spec/SHA256SUMS")
brief = (P/"source/ORBITRA_COMPACT.md").read_text()
assert sha(P/"source/ORBITRA_COMPACT.md") == "11203d12c2156e06d274f92e5fbff8e42ed8c3a4808b45b2a380ee37e17be364"
rows = re.findall(r"^- ([A-Z0-9]+-\d\d) ([ABCR]) (S\d+|O) (.+)$", brief, re.M)
features = load("features.yaml")
cases = load("verification/scenarios/cases.yaml")
assert len(rows) == len(features) == len(cases) == 131
assert len(set(i for i,*_ in rows)) == 131
assert collections.Counter(s for i,s,o,t in rows) == dict(A=46,B=59,C=19,R=7)
assert set(load("verification/legacy.yaml")) == {r["id"] for r in load("../product/requirements.yaml")}
assert len(load("../financial/invariants.yaml")) == 34
graph = load("execution/graph.yaml")
owners = load("execution/ownership.yaml")["files"]
back = load("execution/control/backlog.yaml")
assert set(graph) == set(back) == {p.stem for p in (P/"execution/tasks").glob("*.md")}
for i,s,o,t in rows:
    f = features[i]
    assert (f["stage"], f["source"], f["outcome"]) == (s,o,t)
    assert f["test"] in cases and f["gap"] and cases[f["test"]]["assertion"]
    assert f["status"] in {"verified","implemented_unverified","partial","missing","blocked","research"}
    assert f["tasks"] and set(f["tasks"]) == {k for k,n in graph.items() if i in n["features"]}, i
    for ref in f["evidence"]["code"] + f["evidence"]["tests"]:
        m = re.fullmatch(r"([^:]+)(?::(\d+)(?:-(\d+))?)?",ref)
        assert m and (root/m[1]).exists(), ref
        if m[2]:
            assert 0 < int(m[2]) <= int(m[3] or m[2]) <= len((root/m[1]).read_text().splitlines()), ref
load_gates=load("execution/gates-r4.yaml")
seen=set()
while len(seen)<len(graph):
    ready={k for k,n in graph.items() if set(n["requires"]+n["accept_after"])<=seen}-seen
    assert ready, ("cycle or unknown dependency", graph.keys()-seen)
    seen.update(ready)
assert set(owners) == {p for n in graph.values() for p in n["paths"]}
for k,n in graph.items():
    assert n["id"]==k and 2<=n["hours"]<=8 and n["lane"]!=n["reviewer"]
    assert all(owners[p]==n["lane"] and ".." not in Path(p).parts and not p.startswith("/") for p in n["paths"])
    assert set(n["features"])<=features.keys() and n["gate"] in load_gates
    assert all((root/p).exists() for p in n["read"])
    assert n["command"] in (P/f"execution/tasks/{k}.md").read_text()
schedules=load("execution/schedules.yaml")
for mix,assignment in {"2C1L":"011111222","3C1L":"011222333","2C2L":"011111223","3C2L":"011222334"}.items():
    q=schedules[mix]["queue"]
    assert set(q)==set(graph)
    until={}
    for k,v in sorted(q.items(),key=lambda item:item[1]["start"]):
        n=graph[k]
        slot=lambda l:"S"+assignment[int(l[-1])]
        assert slot(n["lane"])==v["session"]!=slot(n["reviewer"])
        assert v["end"]-v["start"]==n["hours"] and v["slack"]>=0
        assert all(q[d]["end"]<=v["start"] for d in n["accept_after"])
        for lock in [v["session"]]+n["paths"]:
            assert until.get(lock,0)<=v["start"], (k,lock)
            until[lock]=v["end"]
api=load("architecture/additions.openapi.yaml")
validate(api)
access=load("product/permissions.yaml")
ops=access["operations"]
for path,methods in api["paths"].items():
    for method,v in methods.items():
        op=ops[v["operationId"]]
        assert (method.upper(),path,v["x-roles"])==(op["method"],op["path"],op["roles"])
base=load("architecture/base-operations.yaml")
def routes(source):
    # Tests start at the first cfg(test) module; their routers are not served.
    source=source.split("#[cfg(test)]\nmod ")[0]
    assert ".nest(" not in source, "nested routers are not parsed"
    names=dict(re.findall(r'(?:const|let) (\w+)(?:: &str)? = "(/api/[^"]*)";',source))
    def fill(text):
        for k,v in names.items(): text=text.replace("{%s}"%k,v)
        return text.replace("{{","{").replace("}}","}")
    wrap={k:fill(v) for k,v in re.findall(r'let (\w+) = \|s: &str\| format!\("([^"]*)\{s\}"\);',source)}
    for call in re.finditer(r"\.route\(",source):
        depth,end=1,call.end()
        while depth:
            depth+={"(":1,")":-1}.get(source[end],0); end+=1
        body=source[call.end():end-1]
        m=re.match(r'\s*(?:&(\w+)\("([^"]*)"\)|&format!\("([^"]*)"\)|"([^"]*)"|(\w+))\s*,',body)
        assert m, ("unparsed route",body)
        helper,suffix,formatted,literal,name=m.groups()
        path=wrap[helper]+suffix if helper else fill(formatted) if formatted else literal or names[name]
        methods=re.findall(r"\b(get|post|put|delete|patch)\(",body[m.end():])
        assert methods, ("route without method",path)
        yield from ((x.upper(),path) for x in methods)
# Axum binds path parameters by position, so their names are not part of the wire contract.
def shape(ops_): return {(m,re.sub(r"\{[^}]*\}","{}",path)) for m,path in ops_}
# Unit tests build mock servers with their own routes; only shipped code counts.
sources={f.stem:re.split(r"\n#\[cfg\(test\)\]\n(?:pub(?:\(crate\))? )?mod \w+ \{",f.read_text())[0] for f in (root/"crates/api/src").rglob("*.rs")}
merged=set(re.findall(r"\b(\w+)::routes?r?\(\)",sources["main"].split("pub fn router_with_backend(")[1].split(".fallback(")[0]))
assert merged=={k for k,v in sources.items() if k!="main" and ".route(" in v}, ("router not merged or not found",merged)
registered={op for text in sources.values() for op in routes(text)}
baseline={tuple(v) for k,v in base.items() if k not in ("webhooks","subscribe","unsubscribe")}
assert baseline<=registered, ("baseline routes removed",baseline-registered)
runtime=yaml.safe_load((root/"spec/openapi.yaml").read_text())["paths"]
documented={(m.upper(),path) for path,item in runtime.items() for m in item if m in ("get","post","put","delete","patch")}
# x-served: false marks a specified operation this release does not route.
planned={(m,path) for m,path in documented if runtime[path][m.lower()].get("x-served") is False}
assert not shape(planned)&shape(registered), ("routed but marked x-served: false",sorted(shape(planned)&shape(registered)))
undocumented,unserved=shape(registered)-shape(documented),shape(documented-planned)-shape(registered)
assert not undocumented, ("routes missing from spec/openapi.yaml",sorted(undocumented))
assert not unserved, ("spec/openapi.yaml operations with no route",sorted(unserved))
print("routes",len(shape(registered)))
controls=load("ux/interaction-matrix.yaml")
screens=list((P/"ux/screens").glob("*.md"))
assert len(screens)==len(set(c["route"] for c in controls))==33
assert len(set(c["test"] for c in controls))==len(controls)
all_screens="\n".join(p.read_text() for p in screens)
for c in controls:
    assert c["test"] in all_screens and c["control"] in all_screens
    assert c["event"] in ops or c["event"].startswith(("local:","go:"))
    assert c["next"] in {x["route"] for x in controls}|{"/docs"}
assert all(set(op["roles"])<=set(access["roles"]+list(access["predicates"])) for op in ops.values())
for j in range(1,11):
    assert f"## J{j:02}" in (P/"product/journeys.md").read_text()
claims=load("verification/claims.yaml")
assert all(f"L{i:02}" in claims for i in range(1,9)) and all(f"L-R3-{i:02}" in claims for i in range(1,14))
assert all("V-"+i in claims for i in features)
events=[json.loads(l) for l in (P/"execution/control/events.jsonl").read_text().splitlines()]
for i,e in enumerate(events):
    assert e["id"]==f"P{i+1:03}" and (P/e["evidence"]).exists() and e["next"]
    if i:assert e["previous"]==events[i-1]["state"]
for f in P.rglob("*.yaml"):
    if "source" not in f.relative_to(P).parts: load(f.relative_to(P))
for f in P.rglob("*.json"): json.loads(f.read_text())
for f in P.rglob("*.md"):
    if "source" in f.relative_to(P).parts:continue
    for link in re.findall(r"\]\(([^) ]+)\)",f.read_text()):
        if not link.startswith(("https:","http:","#")):assert (f.parent/link.split("#")[0]).exists(), (f,link)
for units in range(1,10001):
    weights=[6000,3000,1000]
    result=[units*w//10000 for w in weights]
    for j in sorted(range(3),key=lambda j:(-(units*weights[j]%10000),j))[:units-sum(result)]:result[j]+=1
    assert sum(result)==units
assert 10000==8+2+5994+2997+999
if "--preseal" not in sys.argv:
    actual={p.relative_to(P).as_posix() for p in P.rglob("*") if p.is_file() and p.name!="SHA256SUMS" and "control" not in p.relative_to(P).parts and "checkpoints" not in p.relative_to(P).parts}
    assert sealed(P,P/"SHA256SUMS")==actual
print("R4 structural pass",len(features),"requirements",len(graph),"packets",len(schedules),"mixes",len(controls),"controls",len(claims),"claims. No live certification.")
