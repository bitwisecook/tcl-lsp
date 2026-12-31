"""Numbers at the edge (Inf, NaN, 1e400, ...) through `tcl opt`: python3 p.py VERSION NEW [OLD...]   Runs source and optimised text in tclsh.
WRONG = another result, or an error that appears or disappears. Texts of errors may change."""
import sys,subprocess,itertools,pathlib,tempfile,os,re,collections
from concurrent.futures import ThreadPoolExecutor
V,B=sys.argv[1],sys.argv[2:]
N=['Inf','-Inf','inf','NaN','nan','1e400','-1e400','1e-400','1e308','"Inf"','{ Inf }','infinity','0x7fffffffffffffff','99999999999999999999','1.0','08','yes','""']
E={'nn':'!!$b','n':'!$b','v':'$b','pl':'+($b)','mi':'-$b','p0':'$b + 0','m1':'$b * 1','eq':'$b == $b','eqn':'$b == 1e400','lt':'$b > 1','and':'$b && 1','or':'$b || 0','tern':'$b ? 1 : 0','nnp':'!!($b)','eqs':'[string equal $b Inf]','dbl':'double($b)','int':'int($b)','sub':'$b - $b','ne':'!($b == 0)','nnn':'!!!$b'}
C={'if':'proc p {} {set b %N; if {%E} {return yes}; return no}','expr':'proc p {} {set b %N; return [expr {%E}]}','par':'proc p {{b %N}} {if {%E} {return yes}; return no}','while':'proc p {} {set b %N; while {%E} {return in}; return out}','two':'proc p {} {set b %N; set c [expr {%E}]; if {$c} {return $c}; return $c}','cond':'proc p {{k 1}} {if {$k} {set b %N} else {set b 1}; if {%E} {return yes}; return no}','for':'proc p {} {set b %N; for {set i 0} {$i < 1 && (%E)} {incr i} {return in}; return out}'}
P={}
for (i,n),(e,x),(c,t) in itertools.product(enumerate(N),E.items(),C.items()):P[f'{c}.{e}.{i}']=t.replace('%E',x).replace('%N',n)+'\nputs [catch {p} m]:$m\n'
d=pathlib.Path(tempfile.mkdtemp());T='/tmp/steward/bin/tclsh'+V
def many(ts):   # one interpreter per program inside one process
    s=''.join('interp create i\ncatch {interp eval i {%s}} m\ninterp delete i\nputs "\\n@@"\n'%t for t in ts);f=tempfile.NamedTemporaryFile('w',suffix='.tcl',delete=False);f.write(s);f.close()
    r=subprocess.run([T,f.name],capture_output=True,text=True);os.unlink(f.name);o=r.stdout.split('\n@@\n');assert len(o)==len(ts)+1,(len(o),len(ts),r.stderr[:300]);return o[:-1]
def run(ts):
    k=[ts[i:i+200] for i in range(0,len(ts),200)]
    with ThreadPoolExecutor(3) as e:return [x for l in e.map(many,k) for x in l]
K=list(P);W=dict(zip(K,run([P[k] for k in K])));print(V,len(K),'programs, error in the source',sum(v.startswith('1:') for v in W.values()))
for k in K:(d/(k+'.tcl')).write_text(P[k]+'puts END\n')
z=lambda s:'error' if s.startswith('1:') else s
bad={}
for b in B:
    def opt(ks):
        r=subprocess.run(['/home/user/bin/tcl-'+b,'opt','--dialect','tcl'+V]+[str(d/(k+'.tcl')) for k in ks],capture_output=True,text=True);assert r.returncode==0,r.stderr[:200]
        o=re.split(r'puts END;?\n',r.stdout);assert len(o)==len(ks)+1,(len(o),len(ks));return [re.sub(r'(?m)^# .*$','',x).strip()+'\n' for x in o[:-1]]
    L=[K[i:i+120] for i in range(0,len(K),120)]
    with ThreadPoolExecutor(3) as e:O={k:x for ks,l in zip(L,e.map(opt,L)) for k,x in zip(ks,l)}
    G=dict(zip(K,run([O[k] for k in K])));bad[b]={k for k in K if z(G[k])!=z(W[k])}
    print('==',b,'changed text',sum(O[k].strip()!=P[k].strip() for k in K),'WRONG',len(bad[b]),dict(collections.Counter(k.split('.')[1] for k in bad[b])),dict(collections.Counter(N[int(k.split('.')[2])] for k in bad[b])))
    for k in sorted(bad[b])[:4]:print('   ',k,'|',P[k].split('\n')[0],'| want',W[k][:60],'| got',G[k][:60],'|',O[k].split('\nputs')[0][:200].replace('\n','; '))
for b in B[1:]:print('WRONG only on',B[0],'not on',b,len(bad[B[0]]-bad[b]),sorted(bad[B[0]]-bad[b])[:20])
