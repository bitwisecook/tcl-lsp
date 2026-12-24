import p,sys
from concurrent.futures import ThreadPoolExecutor
X={'ge':'[g [expr {$k-1}]]','gs':'[g [string length $k]]','g':'[g $k]','e':'[expr {$k+1}]','gl':'[g [list $k 5]]','gsub':'[g [subst {$k}]]','sge':'[string length [g [expr {$k*10}]]]','q':'"a[g [expr {$k-1}]]"'}
H={'fe':'foreach q %s {puts $q}','fe2':'foreach a {1 2} b %s {puts $a$b}','fet':'foreach q {1 2} {puts [string length %s]}','lmap':'puts [lmap q %s {set q}]','if':'if {[string length %s] > 1} {puts y} else {puts n}','ife':'if {%s eq "0"} {puts y} else {puts n}','elif':'if {0} {} elseif {%s eq "0"} {puts y} else {puts n}','wh':'set c 0; while {%s eq "0" && $c < 2} {incr c}; puts $c','for':'for {set c %s} {[string length $c] < 4} {append c x} {}; puts $c','fort':'for {set c 0} {%s eq "0" && $c < 2} {incr c} {}; puts $c','sw':'switch -- %s {0 {puts zero} 1 {puts one} default {puts d}}','swq':'switch %s 0 {puts zero} default {puts d}','dict':'dict for {a b} [list x %s] {puts $a$b}','cat':'catch {puts %s}','ev':'eval [list puts %s]','ns':'namespace eval :: [list puts %s]','ret':'return %s','err':'catch {error %s} m; puts $m','try':'try {puts %s} finally {puts f}','inc':'set z 1; incr z [string length %s]; puts $z','ass':'lassign %s u v; puts $u$v','up':'uplevel 0 [list puts %s]'}
Q={}
for h,t in H.items():
  for x,y in X.items():
    Q[f'H.{h}.{x}']=p.PRE+'proc p {k} {if {$k == 9} {return z}; set k 1; '+t%y+'; return}\nputs [p 33]\n'
for b in sys.argv[1:]:
    with ThreadPoolExecutor(8) as e:R=list(e.map(p.f,[(k,s,b) for k,s in Q.items()]))
    print(b,len(R),'skip',[r[0] for r in R if r[1]=='skip'],'BAD',[r[0][2:] for r in R if r[1]=='BAD'])
