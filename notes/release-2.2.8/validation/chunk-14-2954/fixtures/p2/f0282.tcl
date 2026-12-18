set l {a b c}
set s abc
set out {}
set acc {}
set i 0
lappend out [lassign {0} i] {[lindex $l $i]}
