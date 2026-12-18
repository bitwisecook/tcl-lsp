set l {a b c}
set s abc
set out {}
set i 5
catch {set i 0} i
list [lindex $l $i]
