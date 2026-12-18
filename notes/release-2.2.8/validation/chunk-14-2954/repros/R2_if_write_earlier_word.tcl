set l {a b c}
set i 5
list [if {1} {set i 0}] [lindex $l $i]
