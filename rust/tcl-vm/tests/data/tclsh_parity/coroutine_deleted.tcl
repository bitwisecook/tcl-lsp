# A deleted coroutine runs nothing but the unset traces of its variables.
if {[info tclversion] < 8.6} {puts none; exit}
proc t args {puts "trace [regsub {Obj\d+} $args Obj]"}
puts "== a constructor"
oo::class create S {
 variable v
 constructor {} {set v 1; trace add variable v unset {t field}; yield in}
 destructor {puts dead}
}
puts [coroutine q S create s]
trace add command s delete {t command}
rename q {}
puts [list [info commands s] [info commands q]]
puts [coroutine q S create s]; q; s destroy
puts "== a constructor in a constructor"
oo::class create Outer {constructor {} {set l [S create inner]}; destructor {puts outer}}
coroutine q Outer create o; rename q {}; puts [list [info commands o] [info commands inner]]
puts "== a constructor that fails"
oo::class create E {constructor {} {error boom}; destructor {puts dead}}
puts [catch {E create e} m]\ $m
puts "== local variables"
proc inner {} {set a(k) 1; trace add variable a(k) unset {t ak}; yield 1; puts never}
proc outer {} {set x 1; trace add variable x unset {t x}; inner; puts never}
coroutine q outer; rename q {}
coroutine q apply {{} {set z 1; trace add variable z unset {t z}; yield}}; rename q {}
puts "== try, catch and leave traces"
proc guarded {} {try {catch {yield 1}; puts never} finally {puts never}}
trace add execution guarded leave {t leave}
coroutine q guarded; rename q {}
puts "== a method's object stays"
oo::class create O {destructor {puts odead}; method m {} {set x 1; trace add variable x unset {t mx}; yield 1}}
O create o1; coroutine q o1 m; rename q {}; puts [info object isa object o1]; o1 destroy
puts "== an unset trace may destroy"
proc kill args {puts killing; K create k2; k2 destroy; k1 destroy}
oo::class create K {destructor {puts "gone [self]"}}
K create k1
proc holder {} {set x 1; trace add variable x unset kill; yield 1}
coroutine q holder; rename q {}
K create k1
oo::class create H {variable v; constructor {} {set v 1; trace add variable v unset kill; yield 1}; destructor {puts H}}
coroutine q H create h; rename q {}; puts [info commands h]
puts [catch {q} m]\ $m
puts "== a destructor stops at the first command that C invokes"
interp bgerror {} {apply {{m o} {lappend ::log error $m}}}
proc p args {lappend ::log called}
foreach {label body} {
 invoked {lappend ::log a; p; lappend ::log b}
 caught {lappend ::log a; catch {p}; lappend ::log b}
 handled {try {p} on error {} {lappend ::log h} finally {lappend ::log f}; lappend ::log e}
 error {catch {error x} m; lappend ::log $m}
 compiled {foreach a {1 2} {lappend ::log $a}; if 1 {set x 3}; for {set i 0} {$i<2} {incr i} {append x $i}; lappend ::log $x}
 string {lappend ::log [string length abc] [string toupper abc]}
 dict {set d [dict create a 1]; dict set d b 2; lappend ::log [dict get $d b]; lappend ::log [dict size $d]}
 list {lappend ::log [list a b] [llength {a b}] [lindex {a b} 1]; lappend ::log [lsort {b a}]}
 method {lappend ::log a; my m; lappend ::log b}
 return {lappend ::log a; return x}
 variable {variable v; lappend ::log [info exists v]; set v 1; unset v; global log; lappend log g}
 upvar {upvar #0 log l; lappend l u; uplevel #0 {p}; lappend ::log z}
} {
 set log {}
 oo::class create T {constructor {} {yield 1}; destructor {}; method m {} {lappend ::log method}}
 oo::define T destructor $body
 coroutine q T create tt; rename q {}
 update
 puts "$label: $log [info commands tt]"
 T destroy
}
