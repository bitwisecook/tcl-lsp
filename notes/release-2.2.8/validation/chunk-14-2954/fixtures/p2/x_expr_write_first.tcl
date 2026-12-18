set l {a b c}
set s abc
set out {}
set i 5
expr {[set i 0] + [string length [lindex $l $i]]}
