set l {a b c}
set s abc
set out {}
set acc {}
set i 1
lappend out {[lindex $l $i]} [foreach i {0} {}]
