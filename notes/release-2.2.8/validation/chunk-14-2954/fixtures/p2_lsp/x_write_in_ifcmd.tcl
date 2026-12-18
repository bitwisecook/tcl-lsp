set l {a b c}
set s abc
set out {}
set i 5
list [if {1} {set i 0}] [lindex $l $i]
