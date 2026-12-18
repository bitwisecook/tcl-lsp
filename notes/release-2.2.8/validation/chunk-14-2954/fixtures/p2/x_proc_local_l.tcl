proc q {} {set l {a b c}; set i 5; list [set i 0] [lindex $l $i]}
q
