"""Generate try programs, compare each with its rewrite: gen.py TCLBIN VERSIONS..."""
import itertools, subprocess, sys, tempfile, os
from concurrent.futures import ThreadPoolExecutor
T, *V = sys.argv[1:]
bodies = ['set x $n','set x 5','set x [f $n]','set x [expr {$n+1}]','puts a; set x $n','set w 1; set x $w','if {$n} {set x 5}',
 'if {$n} {set x 5} else {set x 6}','switch $n 4 {set x 5}','foreach i {1 2} {set x $i}','catch {set x 5}','try {set x 5} finally {puts i}',
 'try {set x 5} on ok q {set v $q}','set x 5; error boom','eval {set x 5}','set a(k) 5','set x 5; set x 6','return -level 0 5','set x 1; incr x',
 'set x 5; return 7','uplevel 0 {set x 5}','namespace eval :: {set x 5}']
hands = ['on ok r {}','on ok r {puts $r}','on ok {r o} {puts $r}','on 0 r {puts $r}','on ok r {set y $r; puts $y}','on error r {puts $r}',
 'on ok r {puts $r} finally {puts e}','on error e {puts $e} on ok r {puts $r}','on ok r - on error r {puts $r}','trap NONE r {puts t} on ok r {puts $r}',
 'on ok {} {puts n}','finally {puts e}','on return r {puts $r}','on ok r {set x $r}; puts $x']
wraps = ['try {%s} %s\nreturn z','try {%s} %s\ncatch {puts $r}\nreturn z','set q [try {%s} %s]\nputs q$q\nreturn z','if {$n} {try {%s} %s}\nreturn z',
 'catch {try {%s} %s} m\nputs m$m\nreturn z','foreach j {1 2} {try {%s} %s}\nreturn z','try {%s} %s']
def job(a):
    b,h,w = a
    src = 'proc f x {return $x}\nproc p n {%s}\nputs [catch {p 4} m]$m\n' % (w % (b,h))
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
rows=list(itertools.product(bodies,hands,wraps))
with ThreadPoolExecutor(3) as ex: res=[r for l in ex.map(job,rows) for r in l]
print(''.join(res)); print(len(rows)*len(V),'runs',len(res),'wrong')
