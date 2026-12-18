set l {a b c}
set i 5
list [uplevel 0 {set i 0}] [lindex $l $i]
