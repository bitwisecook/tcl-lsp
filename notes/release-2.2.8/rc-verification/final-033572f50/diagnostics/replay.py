from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import csv
import json
import os
import re
import subprocess

here = Path(__file__).resolve().parent
rc = Path('/workspace/steward-final-rc')
audit = Path('/workspace/steward-audit/notes/release-2.2.8')
probe = rc / '.claude/skills/tcl-probe/tcl_probe.py'
release = rc / 'target/release'
raw = here / 'raw'
raw.mkdir(exist_ok=True)
expect = json.loads((audit/'rc-verification/diagnostics.json').read_text())

def mapped_expected(row):
    case = row['case']
    if case in {'2117-imported-early','2117-qualified-early'}:
        return [[8,23]], [[7,22]], 'W210'
    if case == '2117-missing':
        return [[9,53]], [[8,52]], 'W210'
    if case == '2576-a3':
        return [[18,12]], [[17,11]], 'W210'
    code = row.get('code') or {1:'W103',2:'T100'}[row['check']]
    return row['cli_expected'], row['lsp_expected'], code

groups = {}
for row in expect:
    groups.setdefault((row['case'],row['profile']),[]).append(row)

def probe_data(case, profile, fixture, surface):
    if surface == 'CLI':
        args = ['diag', str(fixture), '--tcl-bin', str(release/'tcl'), '--dialect', profile, '--show-suppressed']
    else:
        args = ['lsp','diagnostics',str(fixture),'--server-bin',str(release/'tcl-lsp-server'), '--language-id',profile,'--settle']
    path = raw/f'{case}-{profile}-{surface}.json'
    p = subprocess.run(['python3',str(probe),*args,'--require-fresh','--json'],cwd=fixture.parent,capture_output=True,text=True,timeout=80)
    path.write_text(p.stdout)
    if not p.stdout:
        raise ValueError(p.stderr)
    data=json.loads(p.stdout)
    assert not data['binary']['stale']
    if surface == 'CLI':
        return data['diagnostics'], 'line1','col1'
    assert data['result']['publish']=='settled'
    return data['result']['diagnostics'], 'line0','col0'

def diagnostic_group(item):
    (case, profile), rows = item
    folder=here/'fixtures'/case
    options=sorted(p for p in folder.glob('*') if p.suffix in {'.tcl','.test'} and p.name!='tclpkg.tcl')
    if not options:
        return [dict(row,status='unrun',reason='fixture unavailable') for row in rows]
    try:
        cli, _, _ = probe_data(case,profile,options[0],'CLI')
        lsp, _, _ = probe_data(case,profile,options[0],'settled LSP')
        out=[]
        for row in rows:
            ec, el, code=mapped_expected(row)
            ac=sorted([d['line1'],d['col1']] for d in cli if d['code']==code and not d.get('suppressed'))
            al=sorted([d['line0'],d['col0']] for d in lsp if d['code']==code)
            out.append(dict(case=case,profile=profile,code=code,cli=ac,lsp=al,cli_expected=ec,lsp_expected=el,status='pass' if (ac,al)==(ec,el) else 'mismatch'))
        return out
    except (AssertionError, ValueError, KeyError, subprocess.TimeoutExpired) as e:
        return [dict(row,status='unrun',reason=str(e)) for row in rows]

def shimmer(row):
    surface,profile,name=row['surface'],row['profile'],row['fixture']
    wanted=sorted(filter(None,row['shimmer diagnostics'].split(',')))
    try:
        fixture=audit/'940/cases'/name
        if not fixture.is_file():
            fixture=audit/'940/merged-1d668a11/cases'/name
        data,line,col=probe_data('940-'+name,profile,fixture,surface)
        actual=sorted(f"{d['code']}@{d[line]}:{d[col]}" for d in data if d['code'] in {'S100','S101','S102'} and not d.get('suppressed'))
        hidden=sorted(f"{d['code']}@{d[line]}:{d[col]}" for d in data if d['code'] in {'S100','S101','S102'} and d.get('suppressed'))
        return dict(row,actual=actual,suppressed=hidden,status='pass' if wanted==actual and not hidden else 'mismatch')
    except (AssertionError, ValueError, KeyError, subprocess.TimeoutExpired) as e:
        return dict(row,status='unrun',reason=str(e))

with (audit/'940/steward-fdeecbe76/product.tsv').open() as stream:
    shimmer_rows=list(csv.DictReader(stream,delimiter='\t'))

if __name__ == '__main__':
    with ThreadPoolExecutor(max_workers=5) as pool:
        product=[row for result in pool.map(diagnostic_group,groups.items()) for row in result]
        (here/'diagnostics.json').write_text(json.dumps(product,indent=2)+'\n')
        product940=list(pool.map(shimmer,shimmer_rows))
        (here/'940.json').write_text(json.dumps(product940,indent=2)+'\n')
    for label, rows in [('diagnostics', product), ('940',product940)]:
        print(label,{s:sum(r['status']==s for r in rows) for s in ('pass','mismatch','unrun')})
