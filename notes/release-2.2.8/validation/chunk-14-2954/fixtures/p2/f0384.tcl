set l {a b c}
set s abc
set out {}
set acc {}
set i 5
lappend out [set i 0] {[lindex $l $i]}
