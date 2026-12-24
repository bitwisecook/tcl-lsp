import subprocess,sys,os,hashlib,json
from concurrent.futures import ThreadPoolExecutor
B='/tmp/claude-0/s/686306925273/scratchpad/bin/'
W='/tmp/claude-0/s/686306925273/scratchpad/rev72b/w/'
def tcl(f,ver):
    try: p=subprocess.run(['tclsh'+ver,f],capture_output=True,timeout=20,cwd=W,stdin=subprocess.DEVNULL); return (p.stdout,p.stderr,p.returncode)
    except subprocess.TimeoutExpired: return ('TO',)
def opt(b,f,ver):
    try: p=subprocess.run([B+b,'opt','--profile','full','--dialect','tcl'+ver,f],capture_output=True,timeout=60); return p.stdout,p.returncode,p.stderr
    except subprocess.TimeoutExpired: return b'',99,b'TO'
def diag(b,f,ver):
    p=subprocess.run([B+b,'diag','--json','--dialect','tcl'+ver,f],capture_output=True,timeout=60)
    return p.stdout
def codes(b,f,ver,want=('W210','W211','W220')):
    j=json.loads(diag(b,f,ver) or b'{}'); out=[]
    def w(x):
        if isinstance(x,dict):
            if x.get('code') in want: out.append((x['code'],x.get('message'),json.dumps(x.get('range') or x.get('line') or {k:x[k] for k in x if 'line' in k.lower() or 'col' in k.lower()})))
            for v in x.values(): w(v)
        elif isinstance(x,list):
            for v in x: w(v)
    w(j); return sorted(set(out))
def norm(r,f): return tuple(x.replace(f.encode(),b'F') if isinstance(x,bytes) else x for x in r)
def one(src,ver,bins,d=False):
    h=hashlib.md5((ver+src).encode()).hexdigest()[:14]; f=W+h+'.tcl'
    open(f,'w').write(src); o=norm(tcl(f,ver),f); res={}; memo={}
    for b in bins:
        t,rc,e=opt(b,f,ver)
        if rc!=0 or not t: res[b]=('OPTFAIL',rc,e[-300:]); continue
        if t not in memo:
            if t.decode(errors='replace').strip()==src.strip(): memo[t]=o
            else:
                g=W+h+b+'.tcl'; open(g,'wb').write(t); memo[t]=norm(tcl(g,ver),g); os.unlink(g)
        # stderr traces: compare first line only plus stdout, rc
        a=memo[t]; res[b]=(a==o, a, t.decode(errors='replace'), len(a)==3 and len(o)==3 and a[0]==o[0] and a[2]==o[2] and a[1].split(b'\n')[0]==o[1].split(b'\n')[0])
    dg={b:codes(b,f,ver) for b in bins if b!='v227'} if d else None
    os.unlink(f)
    return src,ver,o,res,dg
def run(progs,bins=('k9','k7','j1','v227'),d=False,w=4):
    with ThreadPoolExecutor(w) as p: return list(p.map(lambda x: one(x[0],x[1],bins,d),progs))
def show(r,bins=None,txt=('k9',)):
    s,v,o,res,dg=r; print('=====',v,'\n'+s); print('ORIG',o)
    for b,x in res.items():
        if x[0]=='OPTFAIL': print(b,x)
        else:
            print(b,'ok' if x[0] else ('trace-only' if x[3] else 'WRONG'),'' if x[0] else x[1])
            if b in txt and not x[0]: print('  | '+x[2].replace('\n','\n  | '))
    if dg:
        for b in dg: print(' diag',b,[(c,m) for c,m,_ in dg[b]])
