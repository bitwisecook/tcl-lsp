set l {a b c}
set s abc
set out {}
set acc {}
set i 5
lappend out [foreach i {0} {}] {[lindex $l $i]}
