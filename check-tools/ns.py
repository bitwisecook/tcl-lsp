# ns.py V bins...: ensembles, renames, aliases, imports and class factories (#3412 #3204 #3196 #3202 #3539);
# opt/minify output against tclsh, W123/W128 against "invalid command name"
import sys,subprocess,os,re,collections,itertools
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];v=float(V);os.makedirs('t',exist_ok=True);P={}
SET={'none':'','ens':'namespace ensemble create','cmd':'namespace ensemble create -command ::n::go','cmdset':'namespace ensemble create -command ::n::set','map':'namespace ensemble create -map {x ::n::q}','par':'namespace ensemble create -parameters {z} -map {x ::n::q}','imp':'namespace import ::m::set','impo':'namespace import ::m::other','own':'proc set args {return S$args}','ren':'rename ::m::other ::n::set','al':'interp alias {} ::n::set {} ::m::set','alo':'interp alias {} ::n::foo {} ::m::set','unk':'namespace unknown ::m::u','path':'namespace path ::m'}
if v<8.5:
    for k in('ens','cmd','cmdset','map','par','unk','path'):SET.pop(k)
BD={'pack':'set a false; set b false; set c 1; foreach q $x {puts $a$b$c}','fold':'set a 4; if {$a == 4} {puts four} else {puts no}; return $a','dead':'set a 1; set a 2; return $a','cat':'set r [catch {set zz} m]; return $r$m','late':'set a [llength $x]; set b $a; return [expr {$a+$b}]'}
for (s,a),(k,b),o in itertools.product(SET.items(),BD.items(),('in','out','after')):
    d=f'proc p {{x}} {{{b}}}\nproc q args {{return Q$args}}'
    body={'in':f'namespace eval ::n {{\n{a}\n{d}\n}}','out':f'namespace eval ::n {{}}\nnamespace eval ::n {{{a}}}\n'+d.replace('proc p','proc ::n::p').replace('proc q','proc ::n::q'),'after':f'namespace eval ::n {{\n{d}\n}}\nputs [catch {{::n::p {{1 2}}}} m]:$m\nnamespace eval ::n {{{a}}}'}[o]
    P[f'E.{s}.{k}.{o}']='namespace eval ::m {namespace export *; proc set args {return M$args}; proc other args {return O$args}; proc u args {return U}}\n'+body+'\nputs [catch {::n::p {1 2}} m]:$m\nputs [catch {::n::p {}} m]:$m\n'
DST=['tclLog','::tcl::mathop::+','::oo::define','set','fresh','::fresh2','::n::x','::nope::x','auto_execok','unknown','srcQ','tcl::prefix','','lassign','lremove','::tcl::mathfunc::abs']
USE={'src':'puts [srcQ]','dst':'puts [catch {%d} m]','both':'puts [catch {srcQ} m]:$m\nputs [catch {%d} m]:$m','proc':'proc w {} {return [srcQ]}\nputs [w]','redef':'proc srcQ {} {return two}\nputs [srcQ]'}
FORM={'plain':'rename srcQ {%d}','cat':'catch {rename srcQ {%d}}','proc':'proc r {} {rename srcQ {%d}}\ncatch r','if':'if {[info commands zz] eq {}} {catch {rename srcQ {%d}}}','ev':'catch {eval {rename srcQ {%d}}}','ns':'catch {namespace eval n {rename ::srcQ {%d}}}'}
for (i,d),(f,a),(u,c) in itertools.product(enumerate(DST),FORM.items(),USE.items()):
    P[f'R.{i}.{f}.{u}']='namespace eval n {}\nproc srcQ {} {return ok}\n'+a.replace('%d',d)+'\n'+c.replace('%d',d or 'srcQ')+'\n'
A=['interp alias {} ::dst::p {} ::other','interp alias {} ::dst::p {} ::third','namespace eval dst {namespace import -force ::src::p}','namespace eval src {namespace import -force ::other2::p}','proc ::dst::p {} {return own}','rename ::dst::p ::dst::old','rename ::src::p ::src::old','rename ::dst::p {}','namespace eval dst {namespace forget ::src::p}','proc ::src::p {} {return src2}']
for i,j in itertools.permutations(range(len(A)),2):
    P[f'I.{i}.{j}']='namespace eval src {proc p {} {return src}; namespace export p}\nnamespace eval other2 {proc p {} {return other2}; namespace export p}\nproc other {} {return other}\nproc third {} {return third}\nnamespace eval dst {namespace import ::src::p}\nputs [dst::p]\n'+f'puts [catch {{{A[i]}}} m]\nputs [catch {{dst::p}} m]:$m\nputs [catch {{{A[j]}}} m]\nputs [catch {{dst::p}} m]:$m\nproc w {{}} {{set r [catch {{::dst::p}} m]; return $r$m}}\nputs [w][catch {{::src::p}} m]$m\n'
def run(f):
    try:r=subprocess.run(['tclsh'+V,f],capture_output=True,text=True,timeout=20,stdin=subprocess.DEVNULL)
    except subprocess.TimeoutExpired:return 'timeout'
    return r.returncode,r.stdout,r.stderr.split('\n')[0]
K=sorted(P);M=int(os.environ.get('M','4'))
for k in K:open(f't/{V}.{k}.tcl','w').write('# @@'+k+'@@\n'+P[k])
def ch(n=40):return [K[i:i+n] for i in range(0,len(K),n)]
fl=lambda L:[f't/{V}.{k}.tcl' for k in L]
def optb(a):
    b,L=a;r=subprocess.run(['../../bin/tcl-'+b,'opt','--profile','full','--dialect','tcl'+V]+fl(L),capture_output=True,text=True);o={}
    for x in re.split(r'(?m)^(?=# @@)',r.stdout):
        m=re.match(r'# @@(.*?)@@',x)
        if m:o[m[1]]=re.split(r'(?m)^# ---',x)[0]
    assert set(o)==set(L),(b,set(L)-set(o),r.stderr[:300]);return b,o
def diagb(a):
    b,L=a;r=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V]+fl(L),capture_output=True,text=True);assert 'diagnostics=' in r.stderr;o={k:set() for k in L}
    for k,p,c in re.findall(r't/'+re.escape(V)+r'\.(\S+?)\.tcl:(\d+:\d+): \w+ +([A-Z]+\d+) ',r.stdout):o[k].add((p,c))
    return b,o
def mini(a):
    b,k,c=a;r=subprocess.run(['../../bin/tcl-'+b,*c,'--dialect','tcl'+V,f't/{V}.{k}.tcl'],capture_output=True,text=True);return b,k,c[-1],r.stdout
def runs(a):
    b,k,c,t=a;g=f't/{V}.{k}.{b}.{c}.out';open(g,'w').write(t);return b,k,c,run(g)
with ThreadPoolExecutor(4) as e:
    W=dict(zip(K,e.map(run,fl(K))));J=[];DG={b:{} for b in B}
    for b,o in e.map(optb,[(b,L) for b in B for L in ch()]):J+=[(b,k,'full',t) for k,t in o.items()]
    for b,o in e.map(diagb,[(b,L) for b in B for L in ch()]):DG[b].update(o)
    J+=list(e.map(mini,[(b,k,c) for b in B for i,k in enumerate(K) for c in (['minify'],['minify','--aggressive']) if i%M==0]))
    bad=collections.defaultdict(list)
    for b,k,c,r in e.map(runs,J):
        if r!=W[k]:bad[b,k].append(c)
X=[(k,W[k],{b:(bad[b,k],DG[b][k]) for b in B}) for k in K]
print('checked: opt',sum(j[2]=='full' for j in J),'minify',sum(j[2]!='full' for j in J))
fam=lambda l:dict(collections.Counter('.'.join(k.split('.')[:2]) for k in l))
print(V,len(X),'fail in tclsh',sum(w[0]!=0 for _,w,_ in X))
for b in B:
    for c in('full','minify','--aggressive'):
        l=[k for k,_,R in X if c in R[b][0]];print(b,c,'wrong',len(l),fam(l),l[:8])
n=B[0]
for o in B[1:]:
    w=[k for k,_,R in X if set(R[n][0])-set(R[o][0])];print('vs',o,'WORSE',len(w),w[:30]);a=collections.Counter();x={}
    for k,t,R in X:
        for s,z in(('LOST',R[o][1]-R[n][1]),('NEW',R[n][1]-R[o][1])):
            for q in z:
                h=(s,q[1],'raises' if t[0] else 'runs');a[h]+=1;x.setdefault(h,[]).append(k+'@'+q[0])
    for h in sorted(a):print('  ',h,a[h],x[h][:12])
