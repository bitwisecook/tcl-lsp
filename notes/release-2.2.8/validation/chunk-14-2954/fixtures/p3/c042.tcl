set l {a b c}
set i 5
proc p {} {global l i; puts {[lindex $l $i]}}; p
