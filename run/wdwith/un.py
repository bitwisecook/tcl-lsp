# nested unset after a dictionary command: 3 builds against tclsh; false = never raises but W210, lost = always raises and only NEW silent
import itertools,subprocess,re,collections,sys
from concurrent.futures import ThreadPoolExecutor
D=['dict with d {}','dict with d {set z 1}','dict update d k a {}','dict with e x {}','set t {}; foreach k {1 2} {dict with d {}}','if {$q} {dict with d {}}','catch {dict with d {}}']
U=['catch {unset a}','if {[info exists a]} {unset a}','if {$q} {unset a}','try {unset a} on error {} {}','switch $q {1 {unset a} default {unset -nocomplain a}}','switch $q {1 {unset a}}','foreach k {1} {catch {unset a}}','while {[info exists a]} {unset a}','catch {catch {unset a}}','eval {catch {unset a}}','if {$q} {catch {unset a}} else {unset -nocomplain a}','catch {error x; unset a}','catch {unset nosuch a}','foreach k {} {unset a}','if {$q} {unset a; set a 1}','catch {unset a; set a 1}','catch {unset d; dict with d {}}','if {![info exists a]} {set a 0} else {unset a; set a 2}']
L=['','set a 2','dict with d {}','dict update d a a {}','catch {dict with d {}}','if {$q} {set a 1}','eval $s','lassign {1 2} a b','incr a']
R=['puts $a','if {[info exists a]} {puts $a}','puts [info exists a]']
J=[(d,u,l,r) for d in D for u in U for l in L for r in R]
import os;T='/tmp/r/un';os.makedirs(T,exist_ok=True)
def body(d,u,l,r):return 'proc p {d e q s} {\n  '+'\n  '.join(x for x in(d,u,l,r) if x)+'\n}\n'
A=['{a 1 b 2 k 3} {x {a 1}} 0 {set a 3}','{b 2 k 3} {x {b 1}} 0 {}','{a 1 b 2 k 3} {x {a 1}} 1 {}','{b 2} {x {}} 1 {set b 1}','{a 5} {x {a 2}} 0 {}']
s=['proc puts x {}']
for n,j in enumerate(J):
    f=f'{T}/{n}.tcl';open(f,'w').write(body(*j))
    s.append('set r {}');s.append(body(*j))
    for a in A:s.append('lappend r [expr {[catch {p %s} m] && $m eq {can\'t read "a": no such variable}}]'%a)
    s.append('::puts stdout "$r"' if 0 else 'chan puts stdout $r')
o=subprocess.run(['tclsh8.6'],input='\n'.join(s),capture_output=True,text=True);O=[[int(c) for c in l.split()] for l in o.stdout.split('\n') if l];assert len(O)==len(J),(len(O),len(J),o.stderr[:300])
W=collections.defaultdict(set)
def diag(a):
    b,i=a
    return b,re.findall(r'/un/(\d+)\.tcl:[^\n]*W210[^\n]*\'a\'',subprocess.run(['/home/user/bin/tcl-'+b,'diag','--enable','W210','--dialect','tcl8.6']+[f'{T}/{k}.tcl' for k in range(i,min(i+200,len(J)))],capture_output=True,text=True).stdout)
B=['p6b','p6','p5h','v227']
with ThreadPoolExecutor(3) as e:
    for b,x in e.map(diag,[(b,i) for b in B for i in range(0,len(J),200)]):W[b]|=set(map(int,x))
al={i for i,r in enumerate(O) if all(r)};ne={i for i,r in enumerate(O) if not any(r)}
print(len(J),'always raises',len(al),'never',len(ne))
for b in B:print(b,'warned',len(W[b]),'always+silent',len(al-W[b]),'never+warned',len(ne&W[b]))
for o in('p5h','v227'):
    x=sorted(al&W[o]-W['p6b']);y=sorted(ne&W['p6b']-W[o]);print('vs',o,'true LOST',len(x),[J[i][:3] for i in x[:6]],'\n   false NEW',len(y),[J[i][:3] for i in y[:6]])
x=sorted(W['p5h']-W['p6b']);so=[i for i in x if any(O[i])]
print('gone vs p5h',len(x),'of them sometimes raising',len(so),'new vs p5h',len(W['p6b']-W['p5h']))
print(collections.Counter(sum(O[i]) for i in x));print(collections.Counter(J[i][1] for i in so).most_common());print(collections.Counter(J[i][2] for i in so).most_common(9));print(collections.Counter(J[i][0] for i in so).most_common(9))
k=[i for i in W['p6b'] if any(O[i])];print('kept sometimes',collections.Counter(J[i][1] for i in k).most_common(),collections.Counter(J[i][2] for i in k).most_common())
