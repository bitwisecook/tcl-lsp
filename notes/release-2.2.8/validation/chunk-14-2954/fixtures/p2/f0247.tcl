set l {a b c}
set s abc
set out {}
set acc {}
set i 1
lappend out [set l {}] {[lindex $l $i]}
