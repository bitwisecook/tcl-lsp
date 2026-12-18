set l {a b c}
set s abc
set out {}
proc q {i} {global l; list [lindex $l $i] [set i 0]}
q 5
