set l {a b c}
set s abc
set out {}
set i 5
foreach x [set i 0] [lindex $l $i] {list $x}
