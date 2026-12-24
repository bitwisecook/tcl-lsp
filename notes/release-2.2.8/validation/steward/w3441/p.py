import sys;sys.path.insert(0,'../w299');import val
P={}
L={'evl':'eval [list upvar 1 $nm v]','evq':'eval "upvar 1 $nm v"','ev':'eval upvar 1 $nm v','ul0':'uplevel 0 [list upvar 1 $nm v]','br':'eval {upvar 1 $nm v}','pl':'upvar 1 $nm v'}
for l,x in L.items():
  for c,y in {'if':'if {[bump x] > 3} {puts $x}','ifs':'if {[bump x]} {puts $x}','ifn':'if {[bump x] > 3} {puts $x} else {puts n}','st':'bump x; puts $x','sw':'switch [bump x] {10 {puts $x}}','ca':'if {[catch {bump x}]} {puts e}; puts $x'}.items():
    P[f'{l}.{c}']=f'proc bump {{nm}} {{{x}; incr v}}\nproc p {{}} {{set x 9; {y}}}\np'
val.go(P,sys.argv[1:-1],(sys.argv[-1],))
