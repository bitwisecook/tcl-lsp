import sys,subprocess
from val import go
B='proc bump {n} {upvar 1 $n v; incr v}\n';T='\nset g 1\nc\nputs $g'
X={'wrap':'proc wrap {n} {bump $n}\nproc c {} {wrap ::g}','two':'proc w1 {n} {bump $n}\nproc w2 {n} {w1 $n}\nproc c {} {w2 ::g}','deep':'proc deep {n} {upvar 2 $n v; incr v}\nproc mid {n} {deep $n}\nproc c {} {mid ::g}','comp':'proc c {} {set n ::g; bump $n}','compx':'proc c {} {bump ::[set x g]}','lind':'proc c {} {bump [lindex {::g} 0]}','upl':'proc c {} {uplevel #0 {bump g}}','upll':'proc c {} {uplevel #0 [list bump g]}','lit':'proc c {} {bump ::g}',
'lam':'proc c {} {apply {{} {incr ::g}}}','lamup':'proc c {} {apply {{} {upvar #0 g z; incr z}}}','lamn':'proc c {} {apply {{} {apply {{} {incr ::g}}}}}','lamul':'proc c {} {global g; apply {{} {uplevel 1 {incr g}}}}','lampr':'proc w {} {incr ::g}\nproc c {} {apply {{} {w}}}','lamvar':'proc c {} {set l {{} {incr ::g}}; apply $l}',
'sortn':'proc cmp {a b} {incr ::g; string compare $a $b}\nproc c {} {lsort -command cmp {a b}}','sortl':'proc cmp {a b} {incr ::g; string compare $a $b}\nproc c {} {lsort -command [list cmp] {a b}}','sortv':'proc cmp {a b} {incr ::g; string compare $a $b}\nproc c {} {set k cmp; lsort -command $k {a b}}','sorte':'proc cmp {a b} {incr ::g; string compare $a $b}\nproc c {} {set o {-command cmp}; lsort {*}$o {a b}}','sortla':'proc c {} {lsort -command {apply {{a b} {incr ::g; string compare $a $b}}} {a b}}',
'coro':'proc w {} {incr ::g}\nproc c {} {coroutine k w}','after':'proc c {} {after 0 {bump ::g}; update}','trace':'proc t {args} {bump ::g}\nproc c {} {set ::q 0; trace add variable ::q write t; set ::q 1}','dict':'proc c {} {set d {a 1}; dict with d {incr ::g}}','ifs':'proc c {} {puts [if 1 {incr ::g}]}','sws':'proc c {} {puts [switch 1 1 {incr ::g}]}','cat':'proc c {} {catch {bump ::g}}','eval':'proc c {} {eval {bump ::g}}','evall':'proc c {} {eval [list bump ::g]}','cmdv':'proc c {} {set k bump; $k ::g}','tail':'proc c {} {tailcall bump ::g}','glob':'proc c {} {global g; bump g}','setn':'proc c {} {set n ::g; set $n 5}','incrn':'proc c {} {set n g; incr ::$n}','append':'proc c {} {foreach n {::g} {append $n 7}}','unset':'proc c {} {set n ::g; unset $n; set ::g 9}','reg':'proc c {} {regsub 1 $::g 8 ::g}','scan':'proc c {} {scan 44 %d ::g}','fr':'proc c {} {foreach ::g {3 4} {}}','alias':'interp alias {} al {} bump ::g\nproc c {} {al}','nsev':'proc c {} {namespace eval :: {incr g}}','nsin':'proc c {} {namespace inscope :: {incr g}}','ens':'namespace eval e {proc b {} {incr ::g}; namespace export b; namespace ensemble create}\nproc c {} {e b}','try':'proc c {} {try {error x} on error {} {bump ::g}}','fin':'proc c {} {try {set z 1} finally {bump ::g}}','rec':'proc c {{k 0}} {if {$k<2} {c [expr {$k+1}]} else {bump ::g}}','subst':'proc c {} {subst {[bump ::g]}}','time':'proc c {} {time {bump ::g} 2}'}
P={k:B+v+T for k,v in X.items()}
N='namespace eval ns {variable n 0; proc inc {} {variable n; incr n}}\n'
P.update({'r1':N+'proc q {} {set ns::n 1; ns::inc; return $ns::n}\nputs [q]','r2':N+'proc q {} {set ::ns::n 1; ns::inc; return $ns::n}\nputs [q]','r3':N+'proc q {} {set ns::n 1; ns::inc; return $::ns::n}\nputs [q]','r4':N+'proc q {} {set ns:::n 1; ns::inc; return $ns::n}\nputs [q]','r5':'namespace eval ns {}\nproc i {} {incr ::ns::a(k)}\nproc q {} {set ns::a(k) 1; i; return $ns::a(k)}\nputs [q]','r6':N+'set ns::n 1\nns::inc\nputs $ns::n','r7':N+'proc q {} {set ns::n 1; set ns::n 2}\nq\nputs $ns::n','r8':N+'proc q {} {set ns::n 5}\nproc r {} {set ns::n 1; q; return $ns::n}\nputs [r]'})
D={'fold':'proc c {} {set ::h 1}\nset g dEAd\nset g 2\nc\nputs $g','loc':'proc f {} {set x dEAd\nset x 2\nputs $x}\nf','pure':'proc c {} {return 1}\nproc f {} {set x 3\nc\nputs $x}\nf'}
if __name__=='__main__':
    bins=sys.argv[2:];v=sys.argv[1]
    if v=='8.4':
        for k in list(P):
            if any(w in P[k] for w in('apply','{*}','coroutine','dict ','try ','tailcall','ensemble')):del P[k]
    go({**P,**D},bins,(v,))
    if v=='8.6':
        for b in bins:
            r=[]
            for k,p in D.items():
                open('d.tcl','w').write(p+'\n');t=subprocess.run([b,'opt','--profile','full','--dialect','tcl8.6','d.tcl'],capture_output=True,text=True).stdout
                c='\n'.join(l for l in t.split('\n') if not l.lstrip().startswith('#'));r.append(f"{k}:{'folded' if 'dEAd' not in c and '$x' not in c else 'left'}")
            print(b[-9:],r)
