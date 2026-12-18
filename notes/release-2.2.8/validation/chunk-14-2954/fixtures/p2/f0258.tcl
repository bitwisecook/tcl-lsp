set l {a b c}
set s abc
set out {}
set acc {}
set i 0
lappend out {[lindex $l $i]} [scan 0 %d i]
