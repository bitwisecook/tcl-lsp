set l {a b c}
set s abc
set out {}
set acc {}
set i 1
lappend out [lassign {5} i] {[lindex $l $i]}
