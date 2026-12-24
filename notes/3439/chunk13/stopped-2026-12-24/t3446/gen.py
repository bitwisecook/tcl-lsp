"""Generate try programs, compare each with its rewrite: gen.py TCLBIN VERSIONS..."""
import itertools, subprocess, sys, tempfile, os
from concurrent.futures import ThreadPoolExecutor
T, *V = sys.argv[1:]
firsts = ['set v abc','set v $n','set v 12','set v [string repeat a 3]']
E = ['[expr {$v eq "abc"}]','[expr {[string length $v]+1}]','[string length [expr {$v ne "q"}]]','[expr {$v}]','[expr {"$v" ne "x"} ? 1 : 2]','[expr "[string length $v]"]','[expr {[info exists v]+[string length $v]}]']
writes = [w.replace('@',e) for e in E for w in ['incr t @','foreach q @ {append r $q}','foreach q [list @ 7] {append r $q}','foreach p 1 q @ {append r $q}','foreach {p q} [list 1 @] {append r $q}',
 'for {set i 0} {$i<9 && [incr zz]<5} {incr i @} {append r $i}','set a(@) 1','incr a(@)','foreach a(@) {1 2} {}','set a(1,@) $t','catch {incr t @}','if {$t<5} {incr t @}','lappend r @','append a(@) x','set x @','while {$t<9} {incr t [expr {[string length $v]+3}]}',
 'foreach q @ {set v 1}','foreach v @ {append r $v}','switch @ {1 {append r a} default {append r b}}','dict set d @ 1','unset -nocomplain a(@)','return @','puts @']]
lasts = ['set v 5','set v $n','incr t','unset v','foreach v {8 9} {}','if {$n ne "z"} {set v 2}']
wraps = ['set t 0; %s; %s; %s','foreach j {1 2} {set t 0; %s; %s; %s}']
def job(a):
    b,h,e,w = a
    src = 'proc f x {return $x}\nproc p n {%s}\nputs [catch {p abc} m]$m\n' % (w % (b,h,e)+r'''; foreach y {i k x z w q v t d} {if {[info exists $y]} {lappend r $y [set $y]}}; if {[array exists a]} {foreach y [lsort [array names a]] {lappend r $y $a($y)}}; return $r''')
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
