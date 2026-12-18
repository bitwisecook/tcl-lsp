set l {a b c}
set i 5
expr {[string length [lindex $l $i]] + [set i 0]}
