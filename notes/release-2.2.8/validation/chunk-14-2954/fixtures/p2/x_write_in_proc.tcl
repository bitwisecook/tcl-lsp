set l {a b c}
set s abc
set out {}
proc w {} {upvar i i; set i 0}
set i 5
list [w] [lindex $l $i]
