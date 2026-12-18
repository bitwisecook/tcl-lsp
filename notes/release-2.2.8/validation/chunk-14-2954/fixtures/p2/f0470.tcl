set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 5} {incr i} {}
format %s [set i 0]{[lindex $l [expr {$i + 0}]]}
