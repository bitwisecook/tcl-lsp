"""Generate try programs, compare each with its rewrite: gen.py TCLBIN VERSIONS..."""
import itertools, subprocess, sys, tempfile, os
from concurrent.futures import ThreadPoolExecutor
T, *V = sys.argv[1:]
firsts = ['set i 1','set i $n','set i [f 1]','incr i','set i "k"','set i 1; set k $i']
writes = ['set a($i) 1','set a($i) $n','set a($i) [f 2]','set a($i) [expr {$n*2}]','incr a($i)','incr a($i) $n','append a($i) z','lappend a($i) z',
 'foreach a($i) {5 6} {}','foreach {q a($i)} {5 6} {}','foreach q {7 8} a($i) {5 6} {set w $q}','lassign {4 5} a($i) z','set a(x,$i) 1','set a(${i}) 1','set a([f $i]) 1',
 'set {a($i)} 1','catch {set a($i) 1}','if {$n} {set a($i) 1}','switch $n 4 {set a($i) 1}','while {[incr c]<3} {set a($i) $c}','eval {set a($i) 1}','set a($i) 1; unset a($i)','set x [set a($i) 3]',
 'array set a [list $i 9]','set a($i) $i','set b($i) 1; set a($b($i)) 1','gets stdin a($i)','regexp x x a($i)','foreach q {1 2} {set a($i) $q; set i 3}']
lasts = ['set i 2','set i $n','incr i','unset i','foreach i {8 9} {}','set i 2; set a($i) 7','if {$n} {set i 2}','set z 1']
wraps = ['%s; %s; %s','foreach j {1 2} {%s; %s; %s}','if {$n} {%s; %s; %s}']
def job(a):
    b,h,e,w = a
    src = 'proc f x {return $x}\nproc p n {%s}\nputs [catch {p 4} m]$m\n' % (w % (b,h,e)+r'''; set r {}; foreach v {i k x z w q} {if {[info exists $v]} {lappend r $v [set $v]}}; if {[array exists a]} {foreach v [lsort [array names a]] {lappend r $v $a($v)}}; return $r''')
    out=[]
    with tempfile.TemporaryDirectory() as d:
        p=os.path.join(d,'a.tcl'); open(p,'w').write(src)
        for v in V:
            o=subprocess.run([T,'opt','--profile','full','--dialect','tcl'+v,p],capture_output=True,text=True).stdout
            q=os.path.join(d,'b.tcl'); open(q,'w').write(o)
            r=lambda f: (lambda c:(c.stdout,c.returncode))(subprocess.run(['tclsh'+v,f],capture_output=True,text=True,stdin=subprocess.DEVNULL))
            x,y=r(p),r(q)
            if x!=y: out.append(f'== {v}\n{src}--\n{o}-- {x} {y}\n')
    return out
rows=list(itertools.product(firsts,writes,lasts,wraps))[::int(os.environ.get('STEP','1'))]
with ThreadPoolExecutor(2) as ex: res=[r for l in ex.map(job,rows) for r in l]
print(''.join(res)); print(len(rows)*len(V),'runs',len(res),'wrong')
