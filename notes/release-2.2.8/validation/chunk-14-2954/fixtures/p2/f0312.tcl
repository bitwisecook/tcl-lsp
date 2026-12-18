set l {a b c}
set s abc
set out {}
set acc {}
set i 0
lappend out [set l {a b c d e f g}] {[lindex $l $i]}
