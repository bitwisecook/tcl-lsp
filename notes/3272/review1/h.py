import subprocess,sys,os,hashlib,re,json
from concurrent.futures import ThreadPoolExecutor
B='/tmp/claude-0/s/686306925273/scratchpad/bin/'
D='/tmp/claude-0/s/686306925273/scratchpad/rev72/w2/'; os.makedirs(D,exist_ok=True)
def run(cmd,cwd=None):
    try:
        p=subprocess.run(cmd,capture_output=True,timeout=20,stdin=subprocess.DEVNULL,cwd=cwd); return p.returncode,p.stdout.decode('utf8','replace'),p.stderr.decode('utf8','replace')
    except subprocess.TimeoutExpired: return 'TO','',''
def norm(r):
    e=re.sub(r'line \d+','line N',r[2]); 
    return (r[0],re.sub(r'line \d+','line N',r[1]),'\n'.join(e.split('\n')[:1]))
def tcl(ver,src,key):
    f=D+key+'.tcl'; open(f,'w').write(src); return norm(run(['tclsh'+ver,f]))
def opt(b,ver,f):
    r=run([B+b,'opt','--profile','full','--dialect','tcl'+ver,f])
    return r[0],'\n'.join(l for l in r[1].split('\n') if not l.startswith('#'))+'\n'
def diag(b,ver,f):
    r=run([B+b,'diag','--json','--dialect','tcl'+ver,f])
    return sorted(set(re.findall(r'"(W210|W211|W220)"',r[1]))), r[1]
def one(t):
    src,vers=t; k=hashlib.md5(src.encode()).hexdigest()[:10]; out=[]
    for v in vers:
        kk=k+v.replace('.','')
        o=tcl(v,src,kk+'o'); f=D+kk+'o.tcl'
        if 'TO' in o: continue
        res={}
        for b in BINS:
            rc,s=opt(b,v,f); res[b]=(s, tcl(v,s,kk+b))
        d={b:diags(b,v,f) for b in BINS}
        out.append((src,v,o,res,d))
    return out
def diags(b,v,f):
    r=run([B+b,'diag','--json','--dialect','tcl'+v,f])
    try: j=json.loads(r[1])
    except Exception as e: return [('ERR',r[1][:100])]
    L=[]
    def w(x):
        if isinstance(x,dict):
            if x.get('code') in('W210','W211','W220'): L.append((x['code'],re.sub(r'\s+',' ',x.get('message',''))[:70], json.dumps(x.get('range') or x.get('span') or [x.get('line'),x.get('column')])))
            else:
                for y in x.values(): w(y)
        elif isinstance(x,list):
            for y in x: w(y)
    w(j); return sorted(L)
BINS=['k6','j1']
def main(progs,show=True):
    progs=list(dict.fromkeys(progs)); R=[]
    with ThreadPoolExecutor(8) as ex:
        for r in ex.map(one,progs): R+=r
    stat={'progs':len(progs),'runs':len(R),'worse':0,'same':0,'fixed':0,'errs_orig':0}
    bad=[]
    for src,v,o,res,d in R:
        n=res['k6'][1]!=o; p=res['j1'][1]!=o
        stat['errs_orig']+= o[0]!=0
        if n and not p: stat['worse']+=1; bad.append(('WORSE',src,v,o,res,d))
        elif n: stat['same']+=1; bad.append(('SAME',src,v,o,res,d))
        elif p: stat['fixed']+=1
    dd=[(s,v,o,res,d) for s,v,o,res,d in R if d['k6']!=d['j1']]
    stat['diagdiff']=len(dd); fl=[r for r in R if r[3]['k6'][0]!=r[3]['j1'][0]]; stat['rewrite_differs']=len(fl)
    print(stat); return R,bad,dd
