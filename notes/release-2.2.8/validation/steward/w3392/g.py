import itertools
P={}
# 3316: abrupt bodies in catch within loops
A={'brk':'break','cnt':'continue','ifb':'if {$i==2} break','ifc':'if {$i==2} {continue}','two':'set z 1; break','err':'error e$i','ok':'set z $i','ret':'return r$i','retb':'return -code break','retc':'return -code continue x','ret7':'return -code 7 q$i','call':'bk','callc':'ct'}
L={'foreach':'foreach i {1 2 3} {%s}','for':'for {set i 1} {$i<4} {incr i} {%s}','while':'set i 0; while {$i<3} {incr i; %s}'}
C={'st':'catch {%s}; lappend r $i','res':'catch {%s} m; lappend r $i $m','rc':'lappend r [catch {%s} m] $m','setrc':'set c [catch {%s}]; lappend r $c','ifc':'if {[catch {%s} m]} {lappend r E$m} else {lappend r O$m}','nest':'catch {catch {%s} m; lappend r $m; break} n; lappend r [string length $n]'}
H='proc bk {} {return -code break bb}\nproc ct {} {return -code continue cc}\n'
for (a,x),(l,y),(c,z) in itertools.product(A.items(),L.items(),C.items()):
    b=y%(z%x)
    P[f'16.{a}.{l}.{c}']=H+f'proc p {{}} {{set r {{}}; {b}; lappend r done; return $r}}\nputs [catch p m]:$m'
# 3317
V={'x':'$x','q':'"$x"','ax':'a$x','br':'{$x}','cmd':'[string toupper $x]','arr':'$a(k)','ce':'-code error $x','cb':'-code break $x','c5':'-code 5 $x','l0':'-level 0 $x','ei':'-code error -errorcode {A B} $x','v':'-code $k $x','none':'','two':'"$x $x"'}
U={'set':'set r [catch {return %s} e]; return "$r|$e"','if':'if {[catch {return %s} e]} {return E:$e} else {return O:$e}','st':'catch {return %s} e; return $e','opt':'set r [catch {return %s} e o]; return "$r|$e|[expr {[dict exists $o -code]?[dict get $o -code]:{}}]"','expr':'expr {[catch {return %s} e]+1}','pre':'set y 1; set r [catch {incr y; return %s} e]; return $r$e$y'}
for (v,x),(u,y) in itertools.product(V.items(),U.items()):
    P[f'17.{v}.{u}']='proc p x {set k 3; set a(k) av; %s}\nputs [catch {p "h i"} m]:$m\nputs [catch {p 5} m]:$m'%(y%x)
# 3331
E={'boom':'boom','ret':'ret','err':'error q','retn':'return z','brk':'break','cnt':'continue','cbrk':'bk','ok':'set w 1','uns':'unset k','if':'if {$k ne {}} {boom}'}
D={'with':'dict with d {set k 15; %s; set k 6}','upd':'dict update d k k n n {set k 35; set n new; %s; set k 6}','updd':'dict update d k k {set k 35; %s}','with2':'dict with d in {set k 15; %s; set k 6}'}
F={'plain':'%s','loop':'foreach q {1 2} {%s}; lappend ::log after','catch':'catch {%s} m; lappend ::log $m','sub':'set z [catch {%s} m]; lappend ::log $z'}
for (e,x),(d,y),(f,z) in itertools.product(E.items(),D.items(),F.items()):
    init='{in {k 1} o 2}' if d=='with2' else '{k 1 o 2}'
    P[f'31.{e}.{d}.{f}']=H+'proc boom {} {error x}\nproc ret {} {return -code return R}\nset log {}\nproc p {} {upvar #0 d d; %s}\nset d %s\nputs [catch p m]:$m:$d:$log'%(z%(y%x),init)
# 3362
T={'b':'incr i; if {$i==3} break','c':'incr i; if {$i==3} continue','plain':'incr i','jb':'break','bk':'incr i; if {$i==3} {bk}','ct':'incr i; catch {break}','nest':'if {$i==1} {if {$i} {break}}; incr i','sw':'incr i; switch $i 3 {break}','ret':'incr i; if {$i==3} {return R}','err':'incr i; if {$i==3} {error E}','feb':'incr i; foreach q {1 2} {break}'}
W={'one':'for {set i 0} {$i<5} {%s} {lappend r $i}; lappend r x$i','outer':'foreach j {1 2} {for {set i 0} {$i<5} {%s} {lappend r $j$i}; lappend r x}; lappend r y','body':'for {set i 0} {$i<5} {%s} {if {$i==1} continue; lappend r $i}; lappend r x$i','while':'set n 0; while {$n<2} {incr n; for {set i 0} {$i<5} {%s} {lappend r $n$i}}; lappend r z','catch':'set c [catch {for {set i 0} {$i<5} {%s} {lappend r $i}} m]; lappend r $c $m'}
for (t,x),(w,y) in itertools.product(T.items(),W.items()):
    P[f'62.{t}.{w}']=H+'proc p {} {set r {}; %s; return $r}\nputs [catch p m]:$m'%(y%x)
