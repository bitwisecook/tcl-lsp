set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 5} {incr i} {}
lappend out [foreach i {0} {}] {[lindex $l $i]}
