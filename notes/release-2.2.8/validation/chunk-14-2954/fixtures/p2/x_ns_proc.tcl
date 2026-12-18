namespace eval n {proc q {} {set l {a b c}; set i 5; list {[lindex $l $i]} [lindex $l $i]}}
n::q
