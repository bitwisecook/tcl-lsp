set l {a b c}
set s abc
set out {}
set i 5
switch -- [set i 0] {0 {list [lindex $l $i]}}
