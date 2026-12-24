import sys,pickle,random,json,shutil
from collections import Counter
import h; from h import *
M='# @@SPLIT@@'
def bopt(b,ver,srcs,tag,sub=''):
    d=W+'b'+tag; os.makedirs(d,exist_ok=True); ns=[]
    for i,s in enumerate(srcs):
        open(f'{d}/{i:04}.tcl','w').write(s.rstrip('\n')+f'\n{M}\n'); ns.append(f'{i:04}.tcl')
    p=subprocess.run([B+b,'opt','--profile','full','--dialect','tcl'+ver,*ns],capture_output=True,cwd=d)
    t=p.stdout.decode(errors='replace').split(M)[:-1]
    dg=[None]*len(srcs)
    if b!='v227':
        q=subprocess.run([B+b,'diag','--json','--dialect','tcl'+ver,*ns],capture_output=True,cwd=d)
        for e in json.loads(q.stdout): 
            i=int(e['file'].split('/')[-1][:4]); dg[i]=sorted({(x['code'],x['message']) for x in e['diagnostics'] if x['code'] in('W210','W211','W220')})
    shutil.rmtree(d)
    if p.returncode or len(t)!=len(srcs): print('OPTFAIL',b,ver,p.returncode,p.stderr[-300:],len(t)); return [None]*len(srcs),dg
    return [x.lstrip('\n') for x in t],dg
def ex(j):
    ver,s=j; f=W+hashlib.md5((ver+s).encode()).hexdigest()+'.tcl'; open(f,'w').write(s); o=norm(tcl(f,ver),f); os.unlink(f)
    if len(o)==3: o=(o[0],o[1].split(b'\n')[0],o[2])
    return j,o
def campaign(P,bins=('k9','k7','j1','v227'),n=50):
    P=sorted(set((s.rstrip('\n')+'\n',v) for s,v in P)); jobs=[]
    for v in sorted({v for _,v in P}):
        S=[s for s,x in P if x==v]
        for i in range(0,len(S),n):
            for b in bins: jobs.append((b,v,S[i:i+n],f'{b}{v}_{i}'))
    T={};D={}
    with ThreadPoolExecutor(4) as p:
        for j,(t,dg) in zip(jobs,p.map(lambda j:bopt(*j),jobs)):
            for s,x,y in zip(j[2],t,dg): T[s,j[1],j[0]]=x; D[s,j[1],j[0]]=y
        E=dict(p.map(ex,{(v,s) for s,v in P}|{(k[1],t) for k,t in T.items() if t is not None}))
    r=[]
    for s,v in P:
        o=E[v,s]; r.append(dict(src=s,ver=v,o=o,res={b:(T[s,v,b],E.get((v,T[s,v,b]))) for b in bins},dg={b:D[s,v,b] for b in bins if b!='v227'}))
    return r
def ok(x,b): return x['res'][b][1]==x['o']
def summary(r):
    c=Counter(); 
    for x in r:
        c['n']+=1; c['clean' if x['o'][-1]==0 else 'err']+=1
        c[''.join('.' if ok(x,b) else 'X' for b in x['res'])]+=1
        a=set(x['dg']['k9']);k=set(x['dg']['k7']);j=set(x['dg']['j1'])
        if a-k: c['dg+k7']+=1
        if k-a: c['dg-k7']+=1
    return c
def sh(x,txt=('k9',)):
    print('=====',x['ver']); print(x['src']); print('ORIG',x['o'])
    for b,(t,e) in x['res'].items():
        print(b,'ok' if ok(x,b) else 'WRONG '+repr(e))
        if b in txt and not ok(x,b): print('  | '+(t or 'NONE').split('# -----')[0].rstrip().replace('\n','\n  | '))
    for b,d in x['dg'].items(): print('  diag',b,d)
