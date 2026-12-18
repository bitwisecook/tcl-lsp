set l {a b c}
set i 5
regsub {x} {[lindex $l $i]} y out
