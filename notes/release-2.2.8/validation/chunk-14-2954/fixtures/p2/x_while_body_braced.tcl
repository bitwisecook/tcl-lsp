set l {a b c}
set s abc
set out {}
set i 5
set n 0
while {$n < 1} {incr n; list {[lindex $l $i]}}
