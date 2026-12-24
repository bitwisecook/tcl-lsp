import itertools,subprocess,sys,os
from concurrent.futures import ThreadPoolExecutor
S='/tmp/claude-0/s/431848719114/scratchpad/'
PR='''proc gset {} {set ::n 5; return 1}
proc gread {} {return $::n}
proc up {} {upvar 1 n x; incr x; return 1}
proc upr {} {upvar 1 n x; return $x}
proc up2 {} {upvar 2 n x; incr x; return 1}
proc un {} {uplevel 1 {unset n}; return 1}
proc cmp {a b} {upvar 1 n x; incr x; string compare $a $b}
proc cmpg {a b} {incr ::n; string compare $a $b}
proc cmpr {a b} {upvar 1 n x; puts "r$x"; string compare $a $b}
proc pure {a b} {string compare $a $b}
'''
C=['eval {%s}','catch {%s}','if 1 {%s}','apply {{} {%s}}','apply {{} {if 1 {%s}}}','uplevel #0 {%s}','uplevel #1 {%s}','namespace eval :: {%s}','namespace eval ::k {%s}','expr {[%s]+1}','eval {eval {%s}}','apply {{} {apply {{} {%s}}}}','uplevel 0 {%s}','subst {[%s]}','foreach q 1 {%s}','apply {{} {uplevel 1 {%s}}}']
A=['gset','gread','up','upr','up2','un','incr n','set n 9','set ::n 9','set n','info exists n','lsort -command cmp {b a}','lsort -command cmpg {b a}','lsort -command cmpr {b a}','lsort -command pure {b a}','unset n','upvar 1 n x; incr x','upvar 1 n x; set x','global n; incr n','uplevel 1 {incr n}']
U=['puts [%s]','set r [%s]; puts $r','if {[%s] ne "q"} {puts y}','%s','puts [catch {%s} m]$m']
F=['set n 1; {u}; puts $n; set n 7; puts $n\n','proc p {{}} {{set n 1; {u}; puts $n; set n 7; puts $n}}\nset n 3\np\nputs [catch {{set n}} m]$m\n','proc p {{}} {{global n; set n 1; {u}; puts $n; set n 7; puts $n}}\np\nputs $n\n']
def progs():
    for c,a,u,f in itertools.product(C,A,U,F):
        yield PR+f.format(u=u%(c%a))
def main(b,vs):
    P=list(progs()); d='/dev/shm/nx'; os.makedirs(d,exist_ok=True)
    for i,p in enumerate(P): open(f'{d}/{i}.tcl','w').write(p)
    for v in vs.split(','):
        def one(i):
            o=subprocess.run([S+'bin/'+b,'opt','--profile','full','--dialect','tcl'+v,f'{d}/{i}.tcl'],capture_output=True,text=True).stdout
            t=lambda s:(lambda r:(r.stdout,r.returncode))(subprocess.run([S+'pin/tclsh'+v],input=s,capture_output=True,text=True))
            return i,t(P[i])!=t(o)
        with ThreadPoolExecutor(3) as e: bad=[i for i,x in e.map(one,range(len(P))) if x]
        print(b,v,len(P),'wrong',len(bad),flush=True)
        for i in bad[:int(sys.argv[3])]: print(P[i][len(PR):])
main(sys.argv[1],sys.argv[2])
