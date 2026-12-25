# #2753: 9.1's `lfilter` keeps the first value of each iteration its script accepts.
if {[info tclversion] < 9.1} {puts [catch {lfilter x {1 2} {list 1}} m]; puts $m; exit}
proc t s {puts "[catch {uplevel #0 $s} m o] <$m> [expr {[dict exists $o -errorcode] ? [dict get $o -errorcode] : {}}]"; if {[dict exists $o -errorinfo]} {puts [dict get $o -errorinfo]}}
t {lfilter x {1 2 3 4} {expr {$x > 2}}}
t {lfilter {a b} {1 2 3 4 5} {expr {$b ne {4}}}}
t {lfilter x {1 2 3} y {a b} {string is alpha -strict $y}}
t {lfilter x {} {error no}}
t {lfilter {} {1 2} {list 1}}
t {lfilter x {1 2} {list maybe}}
t {lfilter x {1 2} {list}}
t {lfilter x {yes no on off 1 0 true} {set x}}
t {lfilter x {1 2 3 4} {if {$x == 2} continue; if {$x == 4} break; list 1}}
t {lfilter x {1 2} {error boom}}
t {lfilter x {1 2} {return -code 7 out}}
t {lfilter x {1 2}}
t {lfilter}
t {lfilter x {1 2} y {list 1}}
t "lfilter x \{ {list 1}"
t {lfilter x {a b} {set x changed; list 1}}
t {set x}
t {lfilter x [lseq 1 5] {expr {$x % 2}}}
t {array set arr {}; lfilter arr {1} {list 1}}
proc p {} {set r [lfilter x {1 2 3} {return early}]; return $r}
t p
proc q {} {set l {3 1 2}; lfilter v $l {expr {$v < 3}}}
t q
proc b {} {lfilter v {1 2} {list nope}}
t b
coroutine c apply {{} {yield; lfilter x {1 2 3} {yield $x}}}
t c
t {c 1}
t {c 0}
t {c 1}
set f lfilter
t {$f x {1 2} {error dyn}}
