# nsren.py V bins...: rename in a namespace, relative or absolute; E002/E003 and W-codes against tclsh
import subprocess,itertools,sys,re,os,collections
from concurrent.futures import ThreadPoolExecutor
D={'l':'namespace eval n {proc f {a} {return 1}}','g':'proc f {a} {return 1}','b':'proc f {a} {return 1}\nnamespace eval n {proc f {a b} {return 2}}','nn':'namespace eval n::m {proc f {a} {return 1}}\nproc f {a b c} {return 3}'}
R={'rr':'rename f g','ra':'rename f ::g','ar':'rename ::f g','aa':'rename ::n::f ::n::g','rd':'rename f {}','sub':'rename f m::g','qq':'rename n::f g','blt':'rename string g','bltp':'rename string g; proc string {a} {return s}'}
W={'ne':'namespace eval n {%s}','pr':'namespace eval n {proc h {} {%s}; h}','prc':'proc n::h {} {%s}\nn::h','top':'%s','nem':'namespace eval n::m {%s}','ex':'namespace eval n {if {1} {%s}}'}
A={'':'','new':'namespace eval n {proc f {a b c d} {return 4}}'}
U=['g 1','g 1 2','n::g 1','n::g 1 2','f 1','f 1 2','n::f 1','n::f 1 2','n::m::g 1','g length abc','n::g length abc','namespace eval n {g 1}','namespace eval n {g 1 2}','namespace eval n {f 1}','namespace eval n {f 1 2}']
P={f'{d}.{r}.{w}.{a or "o"}.{i}':f'namespace eval n {{}}\nnamespace eval n::m {{}}\n{D[d]}\n{W[w]%R[r]}\n{A[a]}\nputs [{u}]\n' for d in D for r in R for w in W for a in A for i,u in enumerate(U)}
V=sys.argv[1];K=sorted(P);os.makedirs('tn',exist_ok=True)
for k in K:open(f'tn/{k}.tcl','w').write(P[k])
def tc(k):
    r=subprocess.run(['tclsh'+V,f'tn/{k}.tcl'],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL)
    e=r.stderr.split('\n')[0];return k,e.startswith('wrong #'),r.returncode==0,e
with ThreadPoolExecutor(6) as e:T={k:x for k,*x in e.map(tc,K)}
S={}
for b in sys.argv[2:]:
    S[b]=collections.defaultdict(set)
    def go(L):return subprocess.run(['nice','../../bin/tcl-'+b,'diag','--dialect','tcl'+V]+[f'tn/{k}.tcl' for k in L],capture_output=True,text=True).stdout
    with ThreadPoolExecutor(5) as e:
        for o in e.map(go,[K[i:i+60] for i in range(0,len(K),60)]):
            for k,c in re.findall(r'tn/(\S+)\.tcl:\d+:\d+: \w+ +([A-Z]\d+) ',o):S[b][k].add(c)
    E={k for k in K if S[b][k]&{'E002','E003'}}
    fa=[k for k in K if k in E and T[k][1]];mi=[k for k in K if T[k][0] and k not in E]
    print(V,b,len(K),'runs',sum(x[1] for x in T.values()),'arity FALSE',len(fa),*[dict(collections.Counter(k.split('.')[i] for k in fa)) for i in range(4)],fa[:5],'MISSED',len(mi),'of',sum(x[0] for x in T.values()))
n=sys.argv[2]
for o in sys.argv[3:]:
    for nm,f in(('ADDED',lambda k:S[n][k]-S[o][k]),('GONE',lambda k:S[o][k]-S[n][k])):
        c=collections.defaultdict(list)
        for k in K:
            for x in f(k):c[x,'runs' if T[k][1] else 'wrong#' if T[k][0] else 'other error'].append(k)
        for x,l in sorted(c.items()):print('vs',o,nm,x,len(l),l[:8])
