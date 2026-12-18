set l {a b c}
set s abc
set out {}
proc q {i} {global l; list [set i 0] [lindex $l $i]}
q 5
