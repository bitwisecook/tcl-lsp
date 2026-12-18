set l {a b c}
set s abc
set out {}
for {set i 0} {$i < 5} {incr i} {list [set i 0]}
list [lindex $l $i]
