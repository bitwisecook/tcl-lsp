set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 5} {incr i} {}
list [set i 0] [expr {[lindex $l $i] eq {}}]
