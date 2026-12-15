"""Offline planning checks. Reads the bundle and never authorizes a gate."""
import base64
import binascii
from collections import Counter
from fnmatch import fnmatchcase
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import networkx as nx
import yaml
from jsonschema import Draft202012Validator as Validator, FormatChecker
from openapi_spec_validator import validate

if not __debug__:
    raise RuntimeError("Run without Python optimization")
P = Path(__file__).resolve().parent
source = (P.parent / 'AGENTS.md').read_bytes()
assert hashlib.sha256(source).hexdigest() == 'dc4ff5d90de90f8fd52991342f030d0305aead403782f12ecc0a3873f08e777e'
r2 = source.decode()
parts, required = [], []
for line in r2.split('## 3. Canonical')[1].split('```text')[1].split('```')[0].strip().splitlines():
    depth = (len(line)-len(line.lstrip()))//2
    parts = parts[:depth]+[line.strip().strip('/')]
    path = P.parent.joinpath(*parts)
    if line.endswith('/'):
        assert path.is_dir() and any(path.iterdir()), path
    else:
        required.append(path)
        assert path.stat().st_size > 120, path
print('R2 inventory including mandate', len(required))

class Loader(yaml.SafeLoader):
    def construct_mapping(self, node, deep=False):
        keys = [self.construct_object(k) for k,_ in node.value]
        assert len(set(keys)) == len(keys), ('duplicate keys', node.start_mark)
        return super().construct_mapping(node, deep)

def read(path):
    return (P/path).read_text()
def load(path):
    return yaml.load(read(path+'.yaml'),Loader)
def keyed(items, field='id'):
    by = {x[field]:x for x in items}
    assert len(by)==len(items), ('duplicate',field)
    return by
def matches(value, globs):
    return any(fnmatchcase(value,g) for g in globs)
def unique_json(pairs):
    assert len(dict(pairs)) == len(pairs)
    return dict(pairs)

catalog=json.loads(read('schemas/records.schema.json'))
Validator.check_schema(catalog)
for name, shape in catalog['$defs'].items():
    path=P/name
    value=yaml.load(path.read_text(),Loader) if path.suffix=='.yaml' else json.loads(path.read_text(),object_pairs_hook=unique_json)
    Validator(shape).validate(value)
for f in P.rglob('*.json'):
    value=json.loads(f.read_text(),object_pairs_hook=unique_json)
    if f.name.endswith('.schema.json'):
        Validator.check_schema(value)
    else:
        assert f.relative_to(P).as_posix() in catalog['$defs']
for f in P.rglob('*.yaml'):
    assert f.relative_to(P).as_posix() in catalog['$defs'] or f.name in ('openapi.yaml','evidence-schema.yaml')
Validator.check_schema(load('verification/evidence-schema'))
print('Planning records and fixture shape checks',len(catalog['$defs']))

api=load('interfaces/openapi')
validate(api)
schema=api['components']['schemas']
def verify(k,value):
    Validator({'components':api['components'],'$ref':'#/components/schemas/'+k},format_checker=FormatChecker()).validate(value)
domain=load('interfaces/domain-types')
assert domain['scalars'].items() <= schema.items()
for name,fields in domain['fields'].items():
    decl=schema[name]
    assert list(fields)==decl['required']
    for field,t in fields.items():
        c=decl['properties'][field]
        assert c.get('items',c)['$ref'].split('/')[-1]==t.lstrip('*')
examples=json.loads(read('interfaces/fixtures/http.json'))
cases=keyed(load('verification/test-matrix'))
roles=load('security/authorization-matrix')
ops={}
for path,verbs in api['paths'].items():
    for verb,op in verbs.items():
        oid=op['operationId']
        assert oid not in ops and roles['operations'][oid]==op['x-actor']
        ops[oid]=op
        assert op['x-test'] in cases and examples[oid]['method']==verb.upper()
        assert sorted(re.findall(r'{(\w+)}',path))==sorted(p['name'] for p in op['parameters'] if p['in']=='path')
        for media in list(op['responses'].values())+([op['requestBody']] if 'requestBody' in op else []):
            spec=media['content']['application/json']
            verify(spec['schema']['$ref'].split('/')[-1],spec['example'])
        ex=examples[oid]
        assert ex['response']==op['responses'][str(ex['status'])]['content']['application/json']['example']
        if 'requestBody' in op:
            assert ex['body']==op['requestBody']['content']['application/json']['example']
for line in r2.splitlines():
    if line.startswith(('| GET','| POST','| DELETE')):
        verbs,path=line.split('|')[1:3]
        for verb in verbs.strip().split(' / '):
            assert verb.lower() in api['paths'][path.strip(' `')]
assert set(examples)==set(ops)
print('OpenAPI operations and examples',dict(Counter(op['x-tier'] for op in ops.values())))

fsm=keyed(load('financial/transitions'))
event_schema=json.loads(read('interfaces/event-schemas/transition.schema.json'))
example_event=examples['timeline']['response']['items'][0]
for t in fsm.values():
    for prev in t['prior']:
        item=dict(example_event,machine=t['machine'],type=t['event'],prior=prev,next=t['next'])
        Validator(event_schema).validate(item)
        assert not Validator(event_schema).is_valid(dict(item,next='INVENTED'))
    assert t['terminal']==(not any(x['machine']==t['machine'] and t['next'] in x['prior'] for x in fsm.values()))
for f in (P/'interfaces/fixtures').glob('*.json'):
    if f.stem=='http':
        continue
    a=json.loads(f.read_text())
    assert a['fixture'] and a['intent']['status']==a['milestones'][-1]
    verify('Intent',a['intent'])
    if int(a['actualCredit']):
        assert int(a['sourceGross'])==10*(int(a['actualFee'])+int(a['actualCredit']))
    assert int(a['claimRemaining'])<=int(a['actualCredit'])
print('Transition definitions with positive and negative schema checks',len(fsm))

ddl=read('interfaces/database-schema.md').split('```sql')[1].split('```')[0]
def snake(n):
    return re.sub('([a-z])([A-Z])',r'\1_\2',n).lower()
db={k:v for k,v in re.findall(r'CREATE TABLE (\w+) \((.*?)\);',ddl,re.S)}
for key in domain['persistence']:
    name='orb_'+snake(key)
    for field in domain['fields'][key]:
        assert re.search(r'\b'+snake(field)+r' \S+ NOT NULL',db[name]),(name,field)
for name in db:
    assert f'ALTER TABLE {name} FORCE ROW LEVEL SECURITY' in ddl
    assert f'CREATE POLICY tenant ON {name} ' in ddl
for table,cols in re.findall(r'REFERENCES (\w+)\(([^)]+)\)',ddl):
    assert table in db and all(re.search(r'\b'+c+r'\b',db[table]) for c in cols.split(','))
print('Static DDL coverage only, tables',len(db))

regs=keyed(load('product/requirements'))
trace=keyed(load('traceability'),'requirement')
claims=keyed(load('product/claims-matrix'))
invs=keyed(load('financial/invariants'))
milestones=load('execution/milestones')
packets=keyed(milestones['tasks'])
own=load('architecture/ownership')
risk=load('verification/ci-critical-paths')
screens=keyed(load('ux/sitemap'))
components=keyed(load('ux/component-inventory'))
assert set(screens)==set(keyed(load('ux/screen-state-matrix')))
assert set(trace)=={k for k,r in regs.items() if r['tier']=='H'}=={a['requirement'] for a in claims.values()}
for k,v in trace.items():
    assert all(x in packets and packets[x]['worker']==regs[k]['owner'] for x in v['tasks'])
    assert all(x in cases and cases[x]['requirement']==k for x in v['tests'])
    assert all((P/x).is_file() for x in v['spec'])
    assert set(v['paths'])<=set(packets[v['tasks'][0]]['allowed'])
    assert regs[k]['ux'] in {x['path'] for x in screens.values()}
    assert regs[k]['docs'] in own['writeAllowlist']['E08-D']
for inv in invs.values():
    assert inv['tests'] and all(t in cases for t in inv['tests'])
for test in cases.values():
    assert test['requirement'] in regs and test['invariant'] in invs
assert set(own['domains'])==set(risk['jobs'])=={f'E0{i}' for i in range(1,9)}
assert 'push' not in risk['events'] and risk['default']=='C2'
used={}
for m,files in own['writeAllowlist'].items():
    who=m[:3]
    assignment=read('execution/assignments/'+who+'.md')
    assert risk['jobs'][who]['command'] in assignment
    for file in files:
        assert file in assignment and file not in used and not matches(file,own['sharedReadOnly']),file
        assert [k for k,v in own['domains'].items() if matches(file,v)]==[who],file
        assert matches(file,risk['C2']),file
        used[file]=who
for a in screens.values():
    assert used[a['source']]=='E08' and set(a['methods'])<=set(ops)
    assert set(a['components'])<=set(components)
    for url in a['actions'].values():
        assert url in a['methods'] or url=='local' or url in {b['path'] for b in screens.values()} or 'docs/'+url[6:]+'.md' in used,url
print('Requirements by tier',dict(Counter(x['tier'] for x in regs.values())),'invariants',len(invs),'tests',len(cases),'screens',len(screens),'owned paths',len(used))
gates=keyed(load('execution/gates'))
assert set(gates)=={f'G{i}' for i in range(9)}
g=nx.DiGraph(milestones['edges'])
assert nx.is_directed_acyclic_graph(g) and set(g)==set(milestones['nodes'])
end={}
for k in nx.topological_sort(g):
    v=milestones['nodes'][k]
    start=max([end[j] for j in g.predecessors(k)] or [0])
    end[k]=start+v['h']
    assert (v['es'],v['ef'])==(start,end[k])
    if k in packets:
        a=packets[k]
        assert a['allowed']==own['writeAllowlist'][a['milestone']] and set(a['start'])==set(g.predecessors(k))
        assert a['gate'] in gates and a['hoursActive']+a['reviewHours']==v['h']
back={}
for k in reversed(list(nx.topological_sort(g))):
    v=milestones['nodes'][k]
    back[k]=min([back[j] for j in g.successors(k)] or [120])-v['h']
    assert v['ls']==back[k] and v['slack']==v['ls']-v['es']>=0
assert len(list(g.successors('H0')))==8 and end['G7']==120
for i in range(2,8):
    assert end['G'+str(i)]==int(gates['G'+str(i)]['target'])
for w in own['domains']:
    hours=[]
    for a in packets.values():
        if a['worker']==w:
            hours+=range(a['es'],a['ef'])
    assert len(hours)==len(set(hours))
print('Schedule',len(packets),'packets',len(g),'nodes',len(g.edges),'edges, eight-way H8 start, H120 release')
routes=keyed(load('integrations/route-matrix'),'route_id')
assert list(routes)==schema['RouteId']['enum']
for route in routes.values():
    assert route['enabled'] is False and route['evidence']!='LIVE_VERIFIED'
    assert all(url in read('integrations/sources.md') for url in route['sources'])
    assert route['operation'] in ('TRANSFER','TRANSFER_AND_ACTION')
addresses=set(re.findall(r'\b[GC][A-Z2-7]{55}\b',read('integrations/route-matrix.yaml')))
for addr in addresses:
    raw=base64.b32decode(addr)
    assert raw[0]=={'G':48,'C':16}[addr[0]] and binascii.crc_hqx(raw[:-2],0)==int.from_bytes(raw[-2:],'little')
print('Disabled directed routes',len(routes),'Stellar checksums',len(addresses))
for f in P.rglob('*.md'):
    text=f.read_text()
    for block in re.findall('```bash\\n(.*?)```',text,re.S):
        subprocess.run(['bash','-n'],input=block,text=True,check=True)
    for target in re.findall(r'\]\(([^)]+)\)',text):
        if '://' not in target:
            assert (f.parent / target.split('#')[0]).exists(),(f,target)
print('Markdown relative links and Bash syntax checked')
# check classifier decision table and basic schedule coverage
fixtures=load('verification/classifier-cases')
for row in fixtures:
    classes=[]
    for path in row['files']:
        if row['semantic']=='CRITICAL':
            classes.append('C2')
        elif matches(path,risk['C0']):
            classes.append('C0')
        elif matches(path,risk['C1']):
            classes.append('C1')
        else:
            classes.append('C2')
    assert max(classes)==row['expected']
    allowed={x['name'] for x in risk['jobs'].values()}|set(risk['sharedJobs'])|{'BLOCK_UNMAPPED'}
    assert set(row['jobs'])<=allowed
    assert bool(row['jobs'])==(row['expected']=='C2')
print('CI decision table checks',len(fixtures))
assert set(cases)=={t for rec in trace.values() for t in rec['tests']}
assert all(set(rec['tests'])==set(regs[k]['verification']) for k,rec in trace.items())
assert all(rec['evidence']==regs[k]['evidence'] for k,rec in trace.items())
assert set(routes)==set(schema['RouteId']['enum'])
assert set(own['writeAllowlist'])=={item['milestone'] for item in packets.values()}
assert len([f for f in used if f.startswith('docs/')])==29
assert all(rec['id'] in cases for rec in cases.values())
assert all(c['trigger'].split('(')[0] in read('interfaces/contracts.md') for c in load('interfaces/contract-events'))
assert all((P.parent/k).is_file() for k in ['AGENTS.md','planning/README.md'])
assert set(a['id'] for a in packets.values())=={t for r in trace.values() for t in r['tasks']}
assert all(node in g for r in regs.values() for node in r['dependencies'])
assert all(key in g for key in ('G2','G3','G4','G5','G6','G7'))
assert (P/'interfaces/fixtures/http.json').stat().st_size>0
assert Validator(event_schema).is_valid(example_event)


if '--preseal' not in sys.argv:
    files={}
    for line in read('SHA256SUMS').splitlines():
        digest,path=line.split('  ',1)
        files[path]=digest
        assert hashlib.sha256((P.parent/path).read_bytes()).hexdigest()==digest,path
    expected={'AGENTS.md'}|{f.relative_to(P.parent).as_posix() for f in P.rglob('*') if f.is_file() and f.name!='SHA256SUMS'}
    assert set(files)==expected, expected.symmetric_difference(files)
    print('Verified sealed files',len(files))
print('Structural checks complete. G0 remains BLOCKED.')
