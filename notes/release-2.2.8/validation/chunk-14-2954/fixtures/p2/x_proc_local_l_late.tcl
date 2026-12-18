proc q {} {set l {a b c}; set i 5; list [lindex $l $i] [set i 0]}
q
