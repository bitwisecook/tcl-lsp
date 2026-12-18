set l {a b c}
set s abc
set out {}
set acc {}
set i 5
set x [set i 0][expr {[lindex $l $i] eq {}}]
