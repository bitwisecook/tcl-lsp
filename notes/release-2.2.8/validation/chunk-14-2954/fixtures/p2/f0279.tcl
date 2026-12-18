set l {a b c}
set s abc
set out {}
set acc {}
set i 5
lappend out {[lindex $l $i]} [lassign {0} i]
