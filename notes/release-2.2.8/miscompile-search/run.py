import subprocess,tempfile,os,re,sys
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from cases import C
NEW,OLD,VM=(os.environ.get(k,'') for k in('NEW','OLD','VM'))
def run(a):
    try:
        p=subprocess.run(a,capture_output=True,text=True,timeout=8,errors='replace',stdin=subprocess.DEVNULL);return p.stdout,p.stderr,p.returncode
    except subprocess.TimeoutExpired:return 'TIMEOUT','',9
def f(s,d,n):
    p=os.path.join(d,n);open(p,'w').write(s+'\n');return p
def fmt(r):
    e=r[1].strip().split('\n')[0];return r[0].strip()+((' ERR '+re.sub(r'\S*/\w+\.tcl','F',e)) if r[2] else '')
def one(j):
    k,i,kind,s,v=j
    with tempfile.TemporaryDirectory() as d:
        src=f(s,d,'a.tcl');ref=fmt(run(['tclsh'+v,src]));o=[]
        if kind=='vm':
            g=fmt(run([VM,'--tcl-version',v,src]));return j,ref,[(g==ref,g,[]),(None,'',[])]
        for b in (NEW,OLD):
            a=[b,'opt','--profile','full','--dialect','tcl'+v,src] if kind=='opt' else [b,'minify']+{'min':[],'minc':['--compact'],'mina':['--aggressive']}[kind]+['--dialect','tcl'+v,src]
            r=run(a);t=r[0];codes=sorted(set(re.findall(r'^# (O\d+)',t,re.M)));g=fmt(run(['tclsh'+v,f(t.split('\n\n\n# ---')[0],d,'b.tcl')]));o.append((g==ref,g,codes))
        return j,ref,o
V=sys.argv[1:] or ['8.6']
jobs=[(k,i,a,s,v) for k,x in C.items() for i,(a,s) in enumerate(x) if a!='rt' and (a!='vm' or VM) for v in V]
with ThreadPoolExecutor(4) as e:
    for (k,i,a,s,v),ref,o in e.map(one,jobs):
        n,l=o;print(f"{k:12}{i} {a:4} {v} {'ok ' if n[0] else 'BAD'} v227={'-' if l[0] is None else 'ok' if l[0] else 'BAD'}"+('' if n[0] else f" want={ref[:50]!r} got={n[1][:60]!r} {','.join(n[2])}"))
