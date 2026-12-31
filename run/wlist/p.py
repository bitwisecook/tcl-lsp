# wlist: a read of an unset variable after each kind of script built by list, concat, linsert or format: python3 p.py VERSION NEW OLD...
# "true": the read fails in tclsh for every $c; a build that is silent there has lost the warning. One program per script, place and level.
import sys,os,subprocess,re,collections
from concurrent.futures import ThreadPoolExecutor
V,*B=sys.argv[1:];D=os.path.abspath('t'+os.environ.get('T',''));os.makedirs(D,exist_ok=True)
A={'list':'[list puts $c]','incr':'[list incr z]','listvar':'$q','concat':'[concat puts $c]','linsert':'[linsert {b} 0 puts]','format':'[format {puts %s} 1]','lset':'[list set y $c]','evalw':'[list eval {incr z}]','nested':'[list if 1 {incr z}]','nestl':'[list if 1 [list incr z]]','two':'[list puts $c]; puts [list $c]','err':'[list error $c]','writes':'[list set b 1]','writev':'[list set $n 1]','data':'$s','evals':'[list eval $s]','cmdv':'[list $n 1]'}
S={'eval':'eval %s','catch':'catch %s','ifcatch':'if {[catch %s m]} {puts $m}','if':'if {1} %s','ifc':'if {$c} %s','else':'if {$c} {incr z} else %s','while':'while {[incr z]<3} %s','whilec':'while {[catch %s]} {if {[incr z]>2} break}','for':'for {set i 0} {$i<2} {incr i} %s','foreach':'foreach i {1 2} %s','time':'time %s','up':'uplevel 0 %s','try':'catch {try %s}','switch':'switch $c 0 %s 1 {}','exp':'catch {{*}%s}','setc':'set r [catch %s]','cond':'if {[llength %s]} {incr z}','incatch':'catch {eval %s}','inloop':'foreach i {1 2} {catch %s}','ns':'namespace eval :: %s'}
# TRUTH=1 writes truth.tsv
L={'top':'%s\nputs $b\n','proc':'proc p {c s n q} {\nset z 0\n%s\nputs $b\n}\np $c $s $n $q\n','unset':'%s\ncatch {unset b}\nputs $b\n','loop':'foreach k {1 2} {\n%s\nputs $b\n}\n'}
P={}
# PROCS=1: the command word is a procedure or a package's command. p* and m* can't set b, s* set it, u* set another name.
PRE='set c $env(C); set z 0; set s {incr z}; set n puts; set q [list puts $c]\n'
if os.environ.get('PROCS'):
    PRE='''proc ::pq {args} {return $args}
proc ::pn {args} {incr ::z; pq {*}$args}
proc ::pl {n} {set b $n; return $b}
proc ::pc {args} {catch {error $args}; return 1}
namespace eval ::nn {proc f {args} {variable cnt; incr cnt; return 0}; proc g {n} {upvar 1 $n v; return [info exists v]}; namespace export f}
proc ::sg {n} {uplevel 1 [list set $n 1]}
proc ::su {n args} {upvar 1 $n v; set v 1}
proc ::sr {s} {uplevel 1 $s}
proc ::su2 {n} {su $n; uplevel 1 [list set $n 2]}
proc ::uu {n} {upvar 1 $n v; set v 1}
'''+PRE
    A={'pq':'[list pq $c]','pq2':'[list ::pq $c b]','pn':'[list pn $c]','pl':'[list pl $c]','pc':'[list pc $c]','nf':'[list ::nn::f $c]','ng':'[list ::nn::g b]','mc':'[list ::msgcat::mc $c]','ml':'[list msgcat::mclocale]','mt':'[list tcltest::testConstraint $c 1]','cur':'[list [namespace which pq] $c]','code':'[namespace code [list pq $c]]','nestp':'[list if 1 [list pq $c]]','evalp':'[list eval [list pq $c]]','sg':'[list sg b]','su':'[list su b $c]','sr':'[list sr {set b 1}]','sr0':'[list sr {incr z}]','su2':'[list su2 b]','uu':'[list uu other]','sgn':'[list sg $n]','srs':'[list sr $s]'}
    KNOWN=list(A)
KNOWN='list incr lset evalw nested nestl two err'.split() # the command word is written out: nothing here can set b
for a,x in A.items():
    if os.environ.get('KNOWN') and a not in KNOWN:continue
    for s,y in S.items():
        if a in('two',) and s!='eval':continue
        for l,z in L.items():P[f'{a}.{s}.{l}']=('package require msgcat; package require tcltest\n' if a in('mc','ml','mt') else '')+PRE+z%(y%x)
def one(k):
    f=f'{D}/{k}.tcl';open(f,'w').write(P[k]);r=[]
    for c in '01':
        o=subprocess.run(['tclsh'+V,f],env=dict(os.environ,C=c),capture_output=True,text=True,timeout=20);r.append(bool(re.search(r'can\'t read "b"',o.stderr)) if o.returncode else False)
    return k,'true' if all(r) else 'some' if any(r) else 'never'
def diag(b,K):
    t=subprocess.run([os.environ.get('BIN','../../bin')+'/tcl-'+b,'diag','--enable','W210','--dialect','tcl'+V]+[f'{D}/{k}.tcl' for k in K],capture_output=True,text=True).stdout
    return {m[1] for m in re.finditer(r"(?m)^\S*/(\S+)\.tcl:\d+:\d+: \w+ +W210 +Variable 'b'",t)}
K=sorted(P)
if os.environ.get('PART'):i,n=map(int,os.environ['PART'].split('/'));K=K[i::n]
with ThreadPoolExecutor(int(os.environ.get('J','3'))) as e:
    T=dict(e.map(one,K));W={b:set().union(*e.map(lambda i:diag(b,K[i::20]),range(20))) for b in B}
print(V,len(K),'programs',dict(collections.Counter(T.values())))
for b in B:print(b,'true warned',sum(k in W[b] for k in K if T[k]=='true'),'some warned',sum(k in W[b] for k in K if T[k]=='some'),'false',sum(k in W[b] for k in K if T[k]=='never'))
if os.environ.get('TRUTH'):open(f'truth-{V}.tsv','w').write(''.join(f'{k}\t{T[k]}\n' for k in K))
if not B:sys.exit()
N=B[0]
for o in B[1:]:
    for t,x,w in(('true','LOST',W[o]-W[N]),('true','NEW',W[N]-W[o]),('some','LOST',W[o]-W[N]),('never','FALSE NEW',W[N]-W[o]),('never','FALSE GONE',W[o]-W[N])):
        q=[k for k in w if T[k]==t];print('vs',o,t,x,len(q),*(dict(collections.Counter(k.split('.')[i] for k in q)) for i in range(3)),sorted(q)[:3])
