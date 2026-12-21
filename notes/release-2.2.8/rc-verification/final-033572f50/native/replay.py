"""Native reference comparisons only. Run python3 replay.py in this directory."""
import hashlib, json, subprocess, tempfile
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path
from functools import cache

root=Path(__file__).resolve().parent
ws=Path('/workspace')
rc=ws/'steward-final-rc'
audit=ws/'steward-audit'
rev='0e1e0e8a8a64eb80f91a9e2f4cd5a6c54ab30963'
base='notes/release-2.2.8/'
pins={'8.4':'8.4.20','8.5':'8.5.19','8.6':'8.6.18','9.0':'9.0.5','9.1':'9.1.0','0.84':'0.84'}
jim=ws/'steward-jim-reference/jimtcl-0.84/jimsh'
def head(p):
    return subprocess.check_output(['git','-C',p,'rev-parse','HEAD'],text=True).strip()
def sha(data):
    return hashlib.sha256(data).hexdigest()
def now():
    return datetime.now(timezone.utc).isoformat()
@cache
def read(path):
    if path.startswith('reporters/'):
        data=(root/path).read_bytes()
        assert sha(data)==sources[path.removeprefix('reporters/')]['sha256']
        return data
    return subprocess.check_output(['git','-C',audit,'show',rev+':'+path])
sources=json.loads((root/'reporters/sources.json').read_text())
meta=dict(started=now(),rc=head(rc),audit=rev,jim_commit=head(jim.parent),shells={},tables={},runner_sha256=sha(Path(__file__).read_bytes()))
assert meta['rc']=='033572f50c298ed5e0fb90f63aa8b43221aa874e'
assert meta['jim_commit']=='d5243a25c488dfe751ef218828f13516e04ea2ba'
for k,pin in pins.items():
    shell=ws/'steward-rust/.reference-bin'/('tclsh'+k) if k!='0.84' else jim
    cmd=[shell,'-e','puts [info patchlevel]'] if shell==jim else [shell]
    version=subprocess.check_output(cmd,input='' if shell==jim else 'puts [info patchlevel]\n',text=True,cwd=root).strip()
    assert version==pin,(k,version)
    exe=shell if shell==jim else Path(shell.read_text().split('"')[1])
    meta['shells'][k]=dict(shell=str(shell),version=version,sha256=sha(shell.read_bytes()),exe=str(exe),exe_sha256=sha(exe.read_bytes()))

def fixture(case,table):
    if case.startswith('2117-'):
        return 'notes/2117/fresh-check/'+case[5:]+'/repro.test'
    if case.startswith('2555-'):
        return 'notes/2555/exact.tcl'
    if case.startswith('group6/'):
        return 'notes/2576/'+case
    if case=='exact':
        return 'reporters/'+('2166' if 'jim-reference' in table else '2574')+'/exact.tcl'
    if case.isdigit():
        return 'reporters/'+case+'/exact.tcl'
    if case.endswith('.tcl'):
        return 'reporters/'+case
    sub='rc-diagnostic-controls/' if 'diagnostic' in table else 'rc-editor-controls/repros/'
    return base+sub+case+'.tcl'

def run(row,work):
    case=row['case']
    inputs=[row['source']]
    cmd=[meta['shells'][row['release']]['shell'],Path(inputs[0]).name]
    if case.startswith('2117-'):
        inputs.extend([base+'tcltest-baseline/native/summarise.tcl',base+'tcltest-baseline/run-2117.tcl'])
        cmd[1:]=['summarise.tcl','repro.test','run-2117.tcl']
    if case=='2555-arg-dir':
        cmd.append('explicit')
    row['argv']=cmd
    row['inputs']={}
    for path in inputs:
        data=read(path)
        row['inputs'][path]=sha(data)
        (work/Path(path).name).write_bytes(data)
    result=subprocess.run(cmd,cwd=work,capture_output=True,text=True,timeout=12,stdin=subprocess.DEVNULL)
    actual=dict(exit=result.returncode,stdout=result.stdout,stderr=result.stderr)
    row['actual']=actual
    if case.startswith('2117-'):
        lines=(result.stdout+'\n'+result.stderr).splitlines()
        actual['failures']=[s for s in lines if s.startswith('==== ') and s.endswith(' FAILED')]
        actual['read_errors']=[s for s in lines if 'can\'t read "' in s and s.startswith('---- errorInfo:')]
    if case.startswith('2555-'):
        output=work/('explicit' if case.endswith('arg-dir') else 'grill')/'foo_bar.txt'
        actual['contents']=output.read_text() if output.exists() else None
    row['diff']=[k for k,v in row['expected'].items() if actual[k]!=v]
    if case.startswith('2117-'):
        failed=int(bool(row['expected']['failures']))
        summary=f"summarise.tcl:\tTotal\t1\tPassed\t{1-failed}\tSkipped\t0\tFailed\t{failed}"
        if result.stderr or not result.stdout.rstrip().endswith(summary):
            row['diff'].append('tcltest summary or stderr')
    row['status']='mismatch' if row['diff'] else 'pass'

rows=[]
excluded=[]
for name in ['rc-verification/tcl-jim.json','2733/merged-tcl-reference.json','940/steward-fdeecbe76/native.json']:
    data=read(base+name)
    meta['tables'][name]=sha(data)
    for i,ref in enumerate(json.loads(data)):
        case=ref.get('case',ref.get('fixture'))
        release=ref.get('release') or ref['patchlevel'].rsplit('.',1)[0]
        if release not in pins:
            assert release.startswith('0.') and float(release)<0.84
            excluded.append(dict(table=name,index=i,release=release,case=case,reason='historical Jim version'))
            continue
        if name.startswith('940/'):
            src=base+'940/'+('cases/' if case[0]<='h' else 'merged-1d668a11/cases/')+case
            assert pins[release]==ref['patchlevel']
        elif name.startswith('2733/'):
            src=base+'2733/repros/'+case
        else:
            src=fixture(case,ref['table'])
        expected={k:ref[k] for k in ('exit','stdout','stderr','contents','failures','read_errors') if k in ref}
        row=dict(table=name,index=i,release=release,case=case,source=src,expected=expected)
        try:
            with tempfile.TemporaryDirectory(dir=root) as tmp:
                run(row,Path(tmp))
        except Exception as err:
            row.update(status='unrun',error=repr(err))
        rows.append(row)
assert len(rows)==417 and len(excluded)==16
assert len({(r["source"],r["case"],r["release"]) for r in rows})==417
meta.update(finished=now(),counts=dict(Counter(r['status'] for r in rows)),per_table={key:dict(Counter(r['status'] for r in rows if r['table']==key)) for key in meta['tables']},excluded=len(excluded))
for name,doc in [('summary',meta),('results',rows),('historical',excluded)]:
    (root/(name+'.json')).write_text(json.dumps(doc,indent=2)+'\n')
print(meta['per_table'])
for r in rows:
    if r['status']!='pass':
        print(r['case'],r['release'],r.get('error',r.get('diff')))
raise SystemExit(int(meta['counts'].get('pass')!=417))
