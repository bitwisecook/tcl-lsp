set l {a b c}
set s abc
set out {}
set acc {}
set i 5
list [set i 5] [expr {[lindex $l $i] eq {}}]
