set l {a b c}
set s abc
set out {}
set i 5
list [uplevel 0 {set i 0}] [lindex $l $i]
