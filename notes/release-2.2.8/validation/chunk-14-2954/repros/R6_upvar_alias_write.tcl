set l {a b c}
set i 5
upvar 0 i j
list [set j 0] [lindex $l $i]
