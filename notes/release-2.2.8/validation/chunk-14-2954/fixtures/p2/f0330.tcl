set l {a b c}
set s abc
set out {}
set acc {}
for {set i 0} {$i < 5} {incr i} {}
lappend out {[lindex $l $i]} [set l {a b c d e f g}]
