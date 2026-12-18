set l {a b c}
set s abc
set out {}
set i 5
list [catch {set z 0} i] [lindex $l $i]
