set l {a b c}
set s abc
set out {}
set i 0
expr {[string length [lindex $l $i]] + [set i 5]}
