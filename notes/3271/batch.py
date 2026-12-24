"""Replay original against rewrite on pinned Tcl; one `tcl opt` run handles many programs.
usage: batch.py BIN OUT.json DIR... [--tcl 8.6,9.0] [--generic] [--base OLD.json] [--v]"""
import sys,pathlib,subprocess,tempfile,json,argparse,os,concurrent.futures as cf
a=argparse.ArgumentParser(); a.add_argument('bin'); a.add_argument('out'); a.add_argument('dirs',nargs='+'); a.add_argument('--tcl',default='8.6'); a.add_argument('--generic',action='store_true'); a.add_argument('--base'); a.add_argument('--v',action='store_true'); a=a.parse_args()
PIN={"8.4":"8.4.20","8.5":"8.5.19","8.6":"8.6.18","9.0":"9.0.5","9.1":"9.1.0"}; TS=a.tcl.split(',')
for s in TS: assert subprocess.run([f'tclsh{s}'],input='puts [info patchlevel]',capture_output=True,text=True).stdout.strip()==PIN[s]
files=[f for d in a.dirs for f in sorted(pathlib.Path(d).glob('*.tcl'))]; M='# @@SPLIT@@'
WRAP="set code [catch {source [lindex $argv 0]} result]\nputs [list SOURCE_RESULT $code $result]\nexit $code\n"
ENV={**os.environ,"LC_ALL":"C.UTF-8"}
def run(c,cwd):
    try: p=subprocess.run(c,capture_output=True,timeout=20,env=ENV,cwd=cwd,stdin=subprocess.DEVNULL)
    except subprocess.TimeoutExpired: return ['timeout','','']
    return [p.returncode,p.stdout.decode('utf-8','backslashreplace'),p.stderr.decode('utf-8','backslashreplace')]
def opt(job):
    dl,fs=job
    with tempfile.TemporaryDirectory() as d:
        ns=[]
        for i,f in enumerate(fs):
            n=f'{i:04}.tcl'; (pathlib.Path(d)/n).write_text(f.read_text().rstrip('\n')+f'\n{M}\n'); ns.append(n)
        o=run([a.bin,'opt','--profile','full','--dialect',dl,*ns],d); assert o[0]==0,o
        ps=o[1].split(M)[:-1]; assert len(ps)==len(fs),(len(ps),len(fs))
        return dl,[(f,p.lstrip('\n')) for f,p in zip(fs,ps)]
def ex(job):
    s,t=job
    with tempfile.TemporaryDirectory() as d:
        p=pathlib.Path(d); (p/'program.tcl').write_text(t); (p/'wrap.tcl').write_text(WRAP)
        return job,[run([f'tclsh{s}','program.tcl'],d),run([f'tclsh{s}','wrap.tcl','program.tcl'],d)]
dls=[f'tcl{s}' for s in TS]+(['tcl'] if a.generic else [])
with cf.ThreadPoolExecutor(4) as e:
    O={}
    for dl,ps in e.map(opt,[(dl,files[i:i+60]) for dl in dls for i in range(0,len(files),60)]):
        for f,t in ps: O[f,dl]=t
    src={f:f.read_text().rstrip('\n')+'\n' for f in files}
    rows=[(f,s,dl) for f in files for s in TS for dl in ([f'tcl{s}']+(['tcl'] if a.generic else []))]
    jobs={(s,src[f]) for f,s,_ in rows}|{(s,O[f,dl]) for f,s,dl in rows}
    R=dict(e.map(ex,jobs))
res={}
for f,s,dl in rows:
    x,y=R[s,src[f]],R[s,O[f,dl]]; res[f'{f.parent.name}/{f.stem}|{s}|{dl}']=dict(ok=x==y,orig=x,new=y,text=O[f,dl])
json.dump(res,open(a.out,'w'))
print(sum(r['ok'] for r in res.values()),'/',len(res),'original errors',sum(r['orig'][0][0]!=0 for r in res.values()))
bad={}
for k,r in res.items():
    if not r['ok']: n,_,v=k.split('|')[0].rpartition('.'); bad.setdefault(n or v,set()).add(v)
if not a.base or a.v:
    for k,v in bad.items(): print(k,*sorted(v))
if a.base:
    old=json.load(open(a.base)); c=[k for k in res if k in old]
    print('old ok',sum(old[k]['ok'] for k in c),'of',len(c)); w=[k for k in c if old[k]['ok'] and not res[k]['ok']]; print('WORSE',len(w),w[:20])
    ch=[k for k in c if old[k]['ok'] and res[k]['ok'] and old[k]['text']!=res[k]['text']]; print('rewrite changed, both ok:',len(ch),sorted({k.split('|')[0] for k in ch})[:60])
    print('still bad:',*[f'{k}({",".join(sorted(v))})' for k,v in bad.items()])
