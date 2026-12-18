set l {a b c}
set s abc
set out {}
set i 5
list [subst {[set i 0]}] [lindex $l $i]
